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
    pub sculk_catalyst: BlockState,
    pub deepslate: BlockState,
    pub coal_ore: BlockState,
    pub deepslate_coal_ore: BlockState,
    pub iron_ore: BlockState,
    pub deepslate_iron_ore: BlockState,
    pub copper_ore: BlockState,
    pub deepslate_copper_ore: BlockState,
    pub gold_ore: BlockState,
    pub deepslate_gold_ore: BlockState,
    pub redstone_ore: BlockState,
    pub deepslate_redstone_ore: BlockState,
    pub lapis_ore: BlockState,
    pub deepslate_lapis_ore: BlockState,
    pub diamond_ore: BlockState,
    pub deepslate_diamond_ore: BlockState,
    pub emerald_ore: BlockState,
    pub deepslate_emerald_ore: BlockState,
    pub tuff: BlockState,
    pub dripstone_block: BlockState,
    pub pointed_dripstone_up: BlockState,
    pub pointed_dripstone_down: BlockState,
    pub moss_block: BlockState,
    pub moss_carpet: BlockState,
    pub cave_vines_lit: BlockState,
    pub cave_vines_plant_lit: BlockState,
    pub sulfur: BlockState,
    pub cinnabar: BlockState,
    pub sulfur_spike_up: BlockState,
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
        materials.sculk_catalyst,
        materials.deepslate,
        materials.coal_ore,
        materials.deepslate_coal_ore,
        materials.iron_ore,
        materials.deepslate_iron_ore,
        materials.copper_ore,
        materials.deepslate_copper_ore,
        materials.gold_ore,
        materials.deepslate_gold_ore,
        materials.redstone_ore,
        materials.deepslate_redstone_ore,
        materials.lapis_ore,
        materials.deepslate_lapis_ore,
        materials.diamond_ore,
        materials.deepslate_diamond_ore,
        materials.emerald_ore,
        materials.deepslate_emerald_ore,
        materials.tuff,
        materials.dripstone_block,
        materials.pointed_dripstone_up,
        materials.pointed_dripstone_down,
        materials.moss_block,
        materials.moss_carpet,
        materials.cave_vines_lit,
        materials.cave_vines_plant_lit,
        materials.sulfur,
        materials.cinnabar,
        materials.sulfur_spike_up,
    ];
    if non_air.contains(&materials.air) {
        return Err(OverworldEnvironmentError::EqualStates);
    }
    let base_x = checked_chunk_origin(snapshot.position.x)?;
    let base_z = checked_chunk_origin(snapshot.position.z)?;

    let mut column_top: [Option<i32>; 256] = [None; 256];
    let mut occupied = [0_u64; 1536]; // 384 * 256 bits (`y = -64..=319`)
    for &(cell, _) in &snapshot.entries {
        let idx = column_index(cell.x, cell.z);
        column_top[idx] = Some(match column_top[idx] {
            Some(prev) => prev.max(cell.y),
            None => cell.y,
        });
        set_occupied(&mut occupied, cell);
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
                if y < top
                    && !is_occupied(
                        &occupied,
                        LocalBlockPos {
                            x: x as u8,
                            y,
                            z: z as u8,
                        },
                    )
                {
                    extra_count += 1;
                }
            }
        }
    }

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
                    if h.is_multiple_of(4) {
                        materials.clay
                    } else {
                        materials.mud
                    }
                }
                FullOverworldBiome::Swamp => {
                    if h.is_multiple_of(3) {
                        materials.clay
                    } else {
                        materials.sand
                    }
                }
                FullOverworldBiome::StonyShore => {
                    if h.is_multiple_of(3) {
                        materials.gravel
                    } else {
                        materials.stone
                    }
                }
                b if b.is_cold_or_deep_ocean() || top <= 55 => {
                    if h.is_multiple_of(5) {
                        materials.clay
                    } else {
                        materials.gravel
                    }
                }
                _ if h.is_multiple_of(6) => materials.clay,
                _ if h.is_multiple_of(4) => materials.gravel,
                _ => materials.sand,
            };
            continue;
        }

        if depth <= 6
            && let Some(surface_block) =
                biome_surface_rule(seed, biome, wx, cell.y, wz, depth, *state, materials)
        {
            *state = surface_block;
            continue;
        }

        if *state == materials.stone {
            *state = full_w2_underground_block(
                seed,
                wx,
                cell.y,
                wz,
                biome,
                || {
                    biomes.biome_wire_id_at(cell.x, cell.y, cell.z)
                        == FullOverworldBiome::DripstoneCaves.wire_id()
                },
                materials,
            );
        }
    }

    // Add Wave 1 fluids/snow first and update `occupied` so Wave 2 cave decorations never collide.
    if extra_count > 0 {
        snapshot
            .entries
            .try_reserve(extra_count)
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
                        let pos = LocalBlockPos { x, y, z };
                        if !is_occupied(&occupied, pos) {
                            let fluid_or_ice = if y == OVERWORLD_SEA_LEVEL && biome.is_frozen() {
                                materials.ice
                            } else {
                                materials.water
                            };
                            set_occupied(&mut occupied, pos);
                            snapshot.entries.push((pos, fluid_or_ice));
                        }
                    }
                } else if biome.is_dry_snowy() && top + 1 < CHUNK_MAX_Y {
                    let pos = LocalBlockPos { x, y: top + 1, z };
                    if !is_occupied(&occupied, pos) {
                        set_occupied(&mut occupied, pos);
                        snapshot.entries.push((pos, materials.snow_layer));
                    }
                }

                for y in -63..=-54 {
                    let pos = LocalBlockPos { x, y, z };
                    if y < top && !is_occupied(&occupied, pos) {
                        let block = if y == -54 && top < -53 {
                            materials.obsidian
                        } else {
                            materials.lava
                        };
                        set_occupied(&mut occupied, pos);
                        snapshot.entries.push((pos, block));
                    }
                }
            }
        }
    }

    // Wave 2 cave biome surface replacement and floor/ceiling decorations (`y in -58..=48`).
    let mut cave_extras: Vec<(LocalBlockPos, BlockState)> = Vec::new();
    let lush_id = FullOverworldBiome::LushCaves.wire_id();
    let dripstone_id = FullOverworldBiome::DripstoneCaves.wire_id();
    let deep_dark_id = FullOverworldBiome::DeepDark.wire_id();
    let sulfur_id = FullOverworldBiome::SulfurCaves.wire_id();

    let terrain_len = snapshot.entries.len();
    for i in 0..terrain_len {
        let (cell, state) = snapshot.entries[i];
        if !(-58..=48).contains(&cell.y) {
            continue;
        }
        if state != materials.stone && state != materials.deepslate {
            continue;
        }
        let cave_biome_id = biomes.biome_wire_id_at(cell.x, cell.y, cell.z);
        if cave_biome_id != lush_id
            && cave_biome_id != dripstone_id
            && cave_biome_id != deep_dark_id
            && cave_biome_id != sulfur_id
        {
            continue;
        }
        let above_pos = LocalBlockPos {
            x: cell.x,
            y: cell.y + 1,
            z: cell.z,
        };
        let below_pos = LocalBlockPos {
            x: cell.x,
            y: cell.y - 1,
            z: cell.z,
        };
        let floor_exposed = !is_occupied(&occupied, above_pos);
        let ceiling_exposed = !is_occupied(&occupied, below_pos);
        if !floor_exposed && !ceiling_exposed {
            continue;
        }

        let wx = base_x + i32::from(cell.x);
        let wz = base_z + i32::from(cell.z);
        let h = hash_3d(seed ^ 0xca7e_b10e, wx, cell.y, wz);

        if cave_biome_id == deep_dark_id {
            if floor_exposed && cell.y < -16 && !h.is_multiple_of(3) {
                snapshot.entries[i].1 = materials.sculk;
                if (h >> 8).is_multiple_of(32) {
                    set_occupied(&mut occupied, above_pos);
                    cave_extras.push((above_pos, materials.sculk_catalyst));
                }
            }
        } else if cave_biome_id == lush_id {
            if floor_exposed && (h >> 4).is_multiple_of(9) {
                snapshot.entries[i].1 = materials.clay;
            } else {
                snapshot.entries[i].1 = materials.moss_block;
            }
            if floor_exposed && (h >> 8) % 10 < 3 {
                set_occupied(&mut occupied, above_pos);
                cave_extras.push((above_pos, materials.moss_carpet));
            } else if ceiling_exposed && (h >> 12).is_multiple_of(6) {
                let len = 1 + ((h >> 16) % 3) as i32;
                let mut vine_coords = [LocalBlockPos { x: 0, y: 0, z: 0 }; 3];
                let mut placed = 0_usize;
                for step in 1..=len {
                    let y = cell.y - step;
                    if y <= -63 {
                        break;
                    }
                    let vpos = LocalBlockPos {
                        x: cell.x,
                        y,
                        z: cell.z,
                    };
                    if is_occupied(&occupied, vpos) {
                        break;
                    }
                    vine_coords[placed] = vpos;
                    placed += 1;
                }
                for (v_idx, &vpos) in vine_coords[..placed].iter().enumerate() {
                    set_occupied(&mut occupied, vpos);
                    let vine_state = if v_idx + 1 == placed {
                        materials.cave_vines_lit
                    } else {
                        materials.cave_vines_plant_lit
                    };
                    cave_extras.push((vpos, vine_state));
                }
            }
        } else if cave_biome_id == dripstone_id {
            let patch = hash_3d(
                seed ^ 0x0d15_704e,
                wx.div_euclid(3),
                cell.y.div_euclid(4),
                wz.div_euclid(3),
            );
            if patch % 9 < 5 {
                snapshot.entries[i].1 = materials.dripstone_block;
                if floor_exposed && (h >> 8) % 9 < 2 {
                    set_occupied(&mut occupied, above_pos);
                    cave_extras.push((above_pos, materials.pointed_dripstone_up));
                } else if ceiling_exposed && (h >> 12) % 9 < 2 {
                    set_occupied(&mut occupied, below_pos);
                    cave_extras.push((below_pos, materials.pointed_dripstone_down));
                }
            }
        } else if cave_biome_id == sulfur_id {
            let mat_roll = h % 10;
            if mat_roll < 6 {
                snapshot.entries[i].1 = materials.sulfur;
                if floor_exposed && (h >> 8).is_multiple_of(7) {
                    set_occupied(&mut occupied, above_pos);
                    cave_extras.push((above_pos, materials.sulfur_spike_up));
                }
            } else if mat_roll < 8 {
                snapshot.entries[i].1 = materials.cinnabar;
            }
        }
    }

    if !cave_extras.is_empty() {
        snapshot
            .entries
            .try_reserve(cave_extras.len())
            .map_err(|_| OverworldEnvironmentError::AllocationCapacity)?;
        snapshot.entries.extend(cave_extras);
    }

    if extra_count > 0 || !snapshot.entries.is_empty() {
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

#[inline]
fn occupied_bit_index(cell: LocalBlockPos) -> Option<(usize, u64)> {
    if !(CHUNK_MIN_Y..CHUNK_MAX_Y).contains(&cell.y) {
        return None;
    }
    let y_idx = usize::try_from(cell.y - CHUNK_MIN_Y).ok()?;
    let bit_idx = y_idx * 256 + column_index(cell.x, cell.z);
    Some((bit_idx >> 6, 1_u64 << (bit_idx & 63)))
}

#[inline]
fn set_occupied(occupied: &mut [u64; 1536], cell: LocalBlockPos) {
    if let Some((word, mask)) = occupied_bit_index(cell) {
        occupied[word] |= mask;
    }
}

#[inline]
fn is_occupied(occupied: &[u64; 1536], cell: LocalBlockPos) -> bool {
    match occupied_bit_index(cell) {
        Some((word, mask)) => (occupied[word] & mask) != 0,
        None => true,
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn full_w2_underground_block(
    seed: i64,
    wx: i32,
    wy: i32,
    wz: i32,
    surface_biome: FullOverworldBiome,
    is_dripstone_cave: impl FnOnce() -> bool,
    m: FullOverworldMaterials,
) -> BlockState {
    let is_deepslate = if wy < -8 {
        true
    } else if wy <= 0 {
        (hash_3d(seed ^ 0x0dee_951a, wx, wy, wz) % 9) as i32 > (wy + 8)
    } else {
        false
    };

    // Single 4x4x4 cell hash (bitshifts, zero integer division) drives all 8 Overworld ores.
    let vein_h = hash_3d(seed ^ 0x4f1e_0001, wx >> 2, wy >> 2, wz >> 2);
    let slot = ((vein_h >> 16) & 0xff) as u32;
    let ox = (vein_h >> 8) & 3;
    let oy = (vein_h >> 10) & 3;
    let oz = (vein_h >> 12) & 3;
    let lx = (wx & 3) as u64;
    let ly = (wy & 3) as u64;
    let lz = (wz & 3) as u64;
    let dist = lx.abs_diff(ox) + ly.abs_diff(oy) + lz.abs_diff(oz);

    if slot < 108 && dist <= 1 {
        let half_roll = (vein_h >> 24) & 1 == 0;
        let ore = match slot {
            // 1. Diamond Ore (y in -63..=16, denser deeper down).
            0..=9 if (-63..=16).contains(&wy) && (wy <= -32 || half_roll) => {
                Some(if is_deepslate {
                    m.deepslate_diamond_ore
                } else {
                    m.diamond_ore
                })
            }
            // 2. Redstone Ore (y in -63..=15).
            10..=23 if (-63..=15).contains(&wy) && (wy <= -24 || half_roll) => {
                Some(if is_deepslate {
                    m.deepslate_redstone_ore
                } else {
                    m.redstone_ore
                })
            }
            // 3. Lapis Lazuli Ore (y in -63..=64).
            24..=32 if (-63..=64).contains(&wy) && ((-32..=32).contains(&wy) || half_roll) => {
                Some(if is_deepslate {
                    m.deepslate_lapis_ore
                } else {
                    m.lapis_ore
                })
            }
            // 4. Gold Ore (y in -63..=32 + elevated Badlands gold y in 32..=256).
            33..=43 => {
                let in_badlands = matches!(
                    surface_biome,
                    FullOverworldBiome::Badlands
                        | FullOverworldBiome::ErodedBadlands
                        | FullOverworldBiome::WoodedBadlands
                );
                if ((-63..=32).contains(&wy) || (in_badlands && (32..=256).contains(&wy)))
                    && ((-48..=16).contains(&wy) || in_badlands || half_roll)
                {
                    Some(if is_deepslate {
                        m.deepslate_gold_ore
                    } else {
                        m.gold_ore
                    })
                } else {
                    None
                }
            }
            // 5. Iron Ore (y in -63..=256).
            44..=61
                if (-63..=256).contains(&wy)
                    && ((-24..=56).contains(&wy) || wy >= 140 || half_roll) =>
            {
                Some(if is_deepslate {
                    m.deepslate_iron_ore
                } else {
                    m.iron_ore
                })
            }
            // 6. Coal Ore (y in -4..=256).
            62..=79 if (-4..=256).contains(&wy) && (wy >= 48 || half_roll) => {
                Some(if is_deepslate {
                    m.deepslate_coal_ore
                } else {
                    m.coal_ore
                })
            }
            // 7. Copper Ore (y in -16..=112, 2x denser in Dripstone Caves).
            80..=107 if (-16..=112).contains(&wy) && (half_roll || is_dripstone_cave()) => {
                Some(if is_deepslate {
                    m.deepslate_copper_ore
                } else {
                    m.copper_ore
                })
            }
            _ => None,
        };
        if let Some(block) = ore {
            return block;
        }
    }

    // 8. Emerald Ore (single-block veins in high mountain biomes).
    if dist == 0
        && (-16..=320).contains(&wy)
        && surface_biome.is_mountain()
        && slot >= if wy >= 120 { 108 } else { 182 }
    {
        return if is_deepslate {
            m.deepslate_emerald_ore
        } else {
            m.emerald_ore
        };
    }

    // 9. Rock Blobs: Tuff (`y in -60..0`) and Granite / Diorite / Andesite (`y >= 0`).
    let blob_h = hash_3d(seed ^ 0x5709_e810, wx >> 3, wy >> 3, wz >> 3);
    if (blob_h & 7) == 0 {
        if (-60..0).contains(&wy) {
            return m.tuff;
        }
        if wy >= 0 {
            return match (blob_h >> 8) % 3 {
                0 => m.granite,
                1 => m.diorite,
                _ => m.andesite,
            };
        }
    }

    if is_deepslate { m.deepslate } else { m.stone }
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
                    if h.is_multiple_of(3) {
                        m.coarse_dirt
                    } else {
                        m.grass
                    }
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
                if biome == FullOverworldBiome::FrozenPeaks && wy >= 95 && h.is_multiple_of(5) {
                    Some(m.ice)
                } else if h.is_multiple_of(9) {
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
                if h.is_multiple_of(8) {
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
                if h.is_multiple_of(4) {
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
            if wy >= 112 && depth == 0 && !h.is_multiple_of(3) {
                Some(m.snow_block)
            } else {
                Some(m.stone)
            }
        }
        FullOverworldBiome::StonyPeaks => {
            if wy >= 90 && (wy + wx.div_euclid(6) + wz.div_euclid(6)).rem_euclid(7) == 0 {
                Some(m.calcite)
            } else if h.is_multiple_of(4) {
                Some(m.andesite)
            } else if h.is_multiple_of(7) {
                Some(m.granite)
            } else {
                Some(m.stone)
            }
        }
        FullOverworldBiome::StonyShore => {
            if h.is_multiple_of(3) && depth <= 2 {
                Some(m.gravel)
            } else {
                Some(m.stone)
            }
        }
        FullOverworldBiome::WindsweptGravellyHills => {
            if depth <= 2 && (wy >= 72 || h.is_multiple_of(2)) {
                Some(if h.is_multiple_of(3) {
                    m.stone
                } else {
                    m.gravel
                })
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
                if h.is_multiple_of(3) {
                    Some(m.coarse_dirt)
                } else if h.is_multiple_of(2) {
                    Some(m.podzol)
                } else {
                    Some(m.grass)
                }
            } else {
                None
            }
        }
        FullOverworldBiome::WindsweptSavanna => {
            if depth <= 1 && h.is_multiple_of(3) {
                Some(m.coarse_dirt)
            } else if depth <= 2 && wy >= 82 && h.is_multiple_of(4) {
                Some(m.stone)
            } else {
                None
            }
        }
        FullOverworldBiome::BambooJungle => {
            if depth == 0 && existing == m.grass && h.is_multiple_of(3) {
                Some(m.podzol)
            } else {
                None
            }
        }
        FullOverworldBiome::MangroveSwamp => {
            if depth <= 2 {
                Some(if depth == 0 && h.is_multiple_of(6) {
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
    if top <= 55 || patch_hash.is_multiple_of(4) {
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
            sculk_catalyst: BlockState(74),
            deepslate: BlockState(22),
            coal_ore: BlockState(23),
            deepslate_coal_ore: BlockState(61),
            iron_ore: BlockState(24),
            deepslate_iron_ore: BlockState(60),
            copper_ore: BlockState(25),
            deepslate_copper_ore: BlockState(70),
            gold_ore: BlockState(58),
            deepslate_gold_ore: BlockState(59),
            redstone_ore: BlockState(66),
            deepslate_redstone_ore: BlockState(67),
            lapis_ore: BlockState(62),
            deepslate_lapis_ore: BlockState(63),
            diamond_ore: BlockState(64),
            deepslate_diamond_ore: BlockState(65),
            emerald_ore: BlockState(68),
            deepslate_emerald_ore: BlockState(69),
            tuff: BlockState(71),
            dripstone_block: BlockState(75),
            pointed_dripstone_up: BlockState(76),
            pointed_dripstone_down: BlockState(77),
            moss_block: BlockState(82),
            moss_carpet: BlockState(81),
            cave_vines_lit: BlockState(79),
            cave_vines_plant_lit: BlockState(80),
            sulfur: BlockState(72),
            cinnabar: BlockState(73),
            sulfur_spike_up: BlockState(78),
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

    #[test]
    fn full_overworld_w2_generates_ores_tuff_and_all_four_cave_biomes()
    -> Result<(), OverworldEnvironmentError> {
        let mats = test_full_materials();
        let make_cave_chunk = |cave_biome: FullOverworldBiome| -> ChunkSnapshot {
            let mut entries = Vec::new();
            for x in 0..16_u8 {
                for z in 0..16_u8 {
                    for y in -64..=160_i32 {
                        // Carve upper (10..=22) and deep (-36..=-24) cave chambers so all cave biomes expose.
                        if (10..=22).contains(&y) || (-36..=-24).contains(&y) {
                            continue;
                        }
                        let st = if y == -64 {
                            mats.bedrock
                        } else if y == 160 {
                            mats.grass
                        } else {
                            mats.stone
                        };
                        entries.push((LocalBlockPos { x, y, z }, st));
                    }
                }
            }
            entries.sort_unstable_by_key(|&(pos, _)| pos);
            let mut wire_sections = [[FullOverworldBiome::JaggedPeaks.wire_id(); 64]; 24];
            for sec in &mut wire_sections[..7] {
                *sec = [cave_biome.wire_id(); 64];
            }
            let grid = ChunkBiomeGrid {
                surface: [FullOverworldBiome::JaggedPeaks; 16],
                has_deep_dark: cave_biome == FullOverworldBiome::DeepDark,
                wire_sections,
            };
            let mut snap = ChunkSnapshot {
                position: ChunkPos { x: 2, z: -2 },
                default_state: mats.air,
                entries,
            };
            let _ = apply_full_overworld_w1_to_chunk(0, &grid, mats, &mut snap);
            snap
        };

        // 1. Lush Caves + Rock Blobs + Ores: verify moss, moss carpet, lit cave vines, tuff & deepslate ores.
        let lush = make_cave_chunk(FullOverworldBiome::LushCaves);
        assert!(lush.entries.iter().any(|&(_, s)| s == mats.moss_block));
        assert!(lush.entries.iter().any(|&(_, s)| s == mats.moss_carpet));
        assert!(lush.entries.iter().any(|&(_, s)| s == mats.cave_vines_lit));
        assert!(lush.entries.iter().any(|&(_, s)| s == mats.tuff));
        assert!(
            lush.entries
                .iter()
                .any(|&(_, s)| s == mats.diamond_ore || s == mats.deepslate_diamond_ore)
        );
        assert!(
            lush.entries
                .iter()
                .any(|&(_, s)| s == mats.redstone_ore || s == mats.deepslate_redstone_ore)
        );
        assert!(lush.entries.iter().any(|&(_, s)| s == mats.emerald_ore));

        // 2. Dripstone Caves: verify dripstone block + pointed dripstone up & down.
        let drip = make_cave_chunk(FullOverworldBiome::DripstoneCaves);
        assert!(drip.entries.iter().any(|&(_, s)| s == mats.dripstone_block));
        assert!(
            drip.entries
                .iter()
                .any(|&(_, s)| s == mats.pointed_dripstone_up)
        );
        assert!(
            drip.entries
                .iter()
                .any(|&(_, s)| s == mats.pointed_dripstone_down)
        );

        // 3. Sulfur Caves: verify sulfur, cinnabar & sulfur spike.
        let sulfur = make_cave_chunk(FullOverworldBiome::SulfurCaves);
        assert!(sulfur.entries.iter().any(|&(_, s)| s == mats.sulfur));
        assert!(sulfur.entries.iter().any(|&(_, s)| s == mats.cinnabar));
        assert!(
            sulfur
                .entries
                .iter()
                .any(|&(_, s)| s == mats.sulfur_spike_up)
        );
        Ok(())
    }
}
