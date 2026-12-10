//! Clean-room MC 26.3 builders for the 24 non-Jigsaw structures across 15 dedicated types:
//! Stronghold, Mineshaft (normal/mesa), OceanMonument, WoodlandMansion, DesertPyramid,
//! JungleTemple, Igloo, SwampHut, Shipwreck (ocean/beached), OceanRuin (cold/warm),
//! BuriedTreasure, RuinedPortal (7 biome variants), NetherFortress, NetherFossil, EndCity.

use ironleaf_model::{BiomeId, ChunkPos, VanillaBlockState, blocks};

use super::data_registries::{
    LiquidSettings, OceanRuinTemp, ProcessorListId, Projection, RUINED_PORTAL_SETUPS,
    RuinedPortalPlacement, StaticHeightProvider,
};
use super::templates::{TemplateId, template_from_name, template_shard_data};
use super::{
    BoundingBox, Mirror, PlacedEntityMeta, PlacedLootChestMeta, PlacedSpawnerMeta, Rotation,
    StructureBlockSink, StructurePiece, eval_height_provider, rotate_state, template_bounding_box,
    transform_relative_pos,
};
use crate::vanilla_features::WorldgenRandom;
use crate::vanilla_surface_rules::cold_enough_to_snow;

// ---------------------------------------------------------------------------
// Procedural Piece Kinds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProceduralPieceKind {
    StrongholdStart,
    StrongholdCorridor {
        len: i32,
        has_chest: bool,
    },
    StrongholdLibrary {
        tall: bool,
    },
    StrongholdPortalRoom,
    MineshaftRoom,
    MineshaftCorridor {
        len: i32,
        has_spawner: bool,
        has_chest: bool,
        mesa: bool,
    },
    DesertPyramid,
    JungleTemple,
    SwampHut,
    OceanMonument,
    BuriedTreasure,
    NetherFortressBridge,
    NetherFortressCorridor {
        len: i32,
        has_chest: bool,
    },
    NetherFortressBlazeRoom,
    NetherFortressWartStairs,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuinedPortalProps {
    pub mossiness: f32,
    pub air_pocket: bool,
    pub overgrown: bool,
    pub vines: bool,
    pub is_cold: bool,
    pub replace_with_blackstone: bool,
}

// ---------------------------------------------------------------------------
// Helper Block Resolution
// ---------------------------------------------------------------------------

#[inline]
fn bstate(name: &str) -> VanillaBlockState {
    blocks::default_state_by_name(name).unwrap_or(VanillaBlockState::AIR)
}

#[inline]
fn bstate_prop(name: &str, prop: &str, val: &str) -> VanillaBlockState {
    let base = bstate(name);
    blocks::with_property(base, prop, val).unwrap_or(base)
}

#[inline]
fn bstate_props(name: &str, pairs: &[(&str, &str)]) -> VanillaBlockState {
    let mut st = bstate(name);
    for &(k, v) in pairs {
        st = blocks::with_property(st, k, v).unwrap_or(st);
    }
    st
}

fn pick_template(name: &str) -> Option<TemplateId> {
    template_from_name(name)
}

#[allow(clippy::too_many_arguments)]
fn fill_box(
    sink: &mut dyn StructureBlockSink,
    bb: BoundingBox,
    clip: BoundingBox,
    x0: i32,
    y0: i32,
    z0: i32,
    x1: i32,
    y1: i32,
    z1: i32,
    rot: Rotation,
    edge: VanillaBlockState,
    inside: VanillaBlockState,
) {
    let min_x = x0.min(x1);
    let max_x = x0.max(x1);
    let min_y = y0.min(y1);
    let max_y = y0.max(y1);
    let min_z = z0.min(z1);
    let max_z = z0.max(z1);
    for ly in min_y..=max_y {
        for lz in min_z..=max_z {
            for lx in min_x..=max_x {
                let is_edge = lx == min_x
                    || lx == max_x
                    || ly == min_y
                    || ly == max_y
                    || lz == min_z
                    || lz == max_z;
                let st = if is_edge { edge } else { inside };
                let (wx, wy, wz) = local_to_world(bb, rot, lx, ly, lz);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, rotate_state(st, rot, Mirror::None));
                }
            }
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn set_local(
    sink: &mut dyn StructureBlockSink,
    bb: BoundingBox,
    clip: BoundingBox,
    rot: Rotation,
    lx: i32,
    ly: i32,
    lz: i32,
    st: VanillaBlockState,
) {
    let (wx, wy, wz) = local_to_world(bb, rot, lx, ly, lz);
    if clip.contains(wx, wy, wz) {
        sink.set_block(wx, wy, wz, rotate_state(st, rot, Mirror::None));
    }
}

#[inline]
fn local_to_world(bb: BoundingBox, rot: Rotation, lx: i32, ly: i32, lz: i32) -> (i32, i32, i32) {
    let wy = bb.min_y + ly;
    let (wx, wz) = match rot {
        Rotation::None => (bb.min_x + lx, bb.min_z + lz),
        Rotation::Clockwise90 => (bb.max_x - lz, bb.min_z + lx),
        Rotation::Clockwise180 => (bb.max_x - lx, bb.max_z - lz),
        Rotation::CounterClockwise90 => (bb.min_x + lz, bb.max_z - lx),
    };
    (wx, wy, wz)
}

fn rotated_box(
    min_x: i32,
    min_y: i32,
    min_z: i32,
    sx: i32,
    sy: i32,
    sz: i32,
    rot: Rotation,
) -> BoundingBox {
    let (wx, wz) = match rot {
        Rotation::None | Rotation::Clockwise180 => (sx, sz),
        Rotation::Clockwise90 | Rotation::CounterClockwise90 => (sz, sx),
    };
    BoundingBox {
        min_x,
        min_y,
        min_z,
        max_x: min_x + wx - 1,
        max_y: min_y + sy - 1,
        max_z: min_z + wz - 1,
    }
}

// ---------------------------------------------------------------------------
// 1. Dedicated Structure Generators -> Vec<StructurePiece>
// ---------------------------------------------------------------------------

pub fn build_buried_treasure(chunk_pos: ChunkPos) -> Vec<StructurePiece> {
    let x = (chunk_pos.x << 4) + 9;
    let z = (chunk_pos.z << 4) + 9;
    let bb = BoundingBox::new(x, 0, z, x, 128, z);
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::BuriedTreasure,
        rotation: Rotation::None,
        ground_level_delta: 0,
    }]
}

pub fn build_desert_pyramid(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let rot = Rotation::random(rng);
    let bb = rotated_box(
        chunk_pos.x << 4,
        surface_y - 4,
        chunk_pos.z << 4,
        21,
        15,
        21,
        rot,
    );
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::DesertPyramid,
        rotation: rot,
        ground_level_delta: 4,
    }]
}

pub fn build_jungle_temple(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let rot = Rotation::random(rng);
    let bb = rotated_box(
        chunk_pos.x << 4,
        surface_y - 3,
        chunk_pos.z << 4,
        12,
        10,
        15,
        rot,
    );
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::JungleTemple,
        rotation: rot,
        ground_level_delta: 3,
    }]
}

pub fn build_swamp_hut(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let rot = Rotation::random(rng);
    let bb = rotated_box(
        chunk_pos.x << 4,
        surface_y - 1,
        chunk_pos.z << 4,
        7,
        7,
        9,
        rot,
    );
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::SwampHut,
        rotation: rot,
        ground_level_delta: 1,
    }]
}

pub fn build_ocean_monument(chunk_pos: ChunkPos, rng: &mut WorldgenRandom) -> Vec<StructurePiece> {
    let rot = Rotation::random(rng);
    let west = (chunk_pos.x << 4) - 29;
    let north = (chunk_pos.z << 4) - 29;
    let bb = BoundingBox::new(west, 39, north, west + 57, 61, north + 57);
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::OceanMonument,
        rotation: rot,
        ground_level_delta: 0,
    }]
}

pub fn build_stronghold(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    sea_level: i32,
    min_y: i32,
) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let start_x = (chunk_pos.x << 4) + 2;
    let start_z = (chunk_pos.z << 4) + 2;
    let rot = Rotation::random(rng);
    let target_y = (min_y + 10) + rng.next_int_bound((sea_level - min_y - 25).max(1));

    // Spiral staircase start
    let start_bb = BoundingBox::new(
        start_x,
        target_y,
        start_z,
        start_x + 4,
        target_y + 10,
        start_z + 4,
    );
    pieces.push(StructurePiece::Procedural {
        bounding_box: start_bb,
        kind: ProceduralPieceKind::StrongholdStart,
        rotation: rot,
        ground_level_delta: 0,
    });

    // Main corridor branch
    let c1_bb = rotated_box(start_x + 5, target_y, start_z, 5, 5, 7, rot);
    pieces.push(StructurePiece::Procedural {
        bounding_box: c1_bb,
        kind: ProceduralPieceKind::StrongholdCorridor {
            len: 7,
            has_chest: true,
        },
        rotation: rot,
        ground_level_delta: 0,
    });

    // Library branch
    let lib_rot = rot.clockwise();
    let lib_bb = rotated_box(start_x - 14, target_y, start_z + 6, 14, 11, 15, lib_rot);
    pieces.push(StructurePiece::Procedural {
        bounding_box: lib_bb,
        kind: ProceduralPieceKind::StrongholdLibrary {
            tall: rng.next_bool(),
        },
        rotation: lib_rot,
        ground_level_delta: 0,
    });

    // Guaranteed 12-frame End Portal room
    let portal_bb = rotated_box(start_x + 5, target_y - 1, start_z + 8, 11, 8, 16, rot);
    pieces.push(StructurePiece::Procedural {
        bounding_box: portal_bb,
        kind: ProceduralPieceKind::StrongholdPortalRoom,
        rotation: rot,
        ground_level_delta: 0,
    });

    pieces
}

pub fn build_mineshaft(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    mesa: bool,
    sea_level: i32,
    min_y: i32,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let rx = (chunk_pos.x << 4) + 2;
    let rz = (chunk_pos.z << 4) + 2;
    let base_y = if mesa {
        if surface_y <= sea_level {
            sea_level
        } else {
            rng.next_int_between_inclusive(sea_level, surface_y)
        }
    } else {
        let span = (sea_level - min_y - 18).max(1);
        min_y + 10 + rng.next_int_bound(span)
    };
    let room_bb = BoundingBox::new(rx, base_y, rz, rx + 7, base_y + 4, rz + 7);
    pieces.push(StructurePiece::Procedural {
        bounding_box: room_bb,
        kind: ProceduralPieceKind::MineshaftRoom,
        rotation: Rotation::None,
        ground_level_delta: 0,
    });
    for (i, rot) in Rotation::ALL.iter().copied().enumerate() {
        let len = 10 + rng.next_int_bound(15);
        let (cx, cz) = match rot {
            Rotation::None => (rx + 2, rz + 8),
            Rotation::Clockwise90 => (rx - len, rz + 2),
            Rotation::Clockwise180 => (rx + 2, rz - len),
            Rotation::CounterClockwise90 => (rx + 8, rz + 2),
        };
        let cbb = rotated_box(cx, base_y, cz, 3, 3, len, rot);
        pieces.push(StructurePiece::Procedural {
            bounding_box: cbb,
            kind: ProceduralPieceKind::MineshaftCorridor {
                len,
                has_spawner: i == 0 && rng.next_int_bound(3) == 0,
                has_chest: rng.next_int_bound(4) == 0,
                mesa,
            },
            rotation: rot,
            ground_level_delta: 0,
        });
    }
    pieces
}

pub fn build_nether_fortress(chunk_pos: ChunkPos, rng: &mut WorldgenRandom) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let bx = (chunk_pos.x << 4) + 2;
    let bz = (chunk_pos.z << 4) + 2;
    let by = rng.next_int_between_inclusive(48, 70);

    // Bridge Crossing (19x10x19)
    let start_bb = BoundingBox::new(bx, by, bz, bx + 18, by + 9, bz + 18);
    pieces.push(StructurePiece::Procedural {
        bounding_box: start_bb,
        kind: ProceduralPieceKind::NetherFortressBridge,
        rotation: Rotation::None,
        ground_level_delta: 0,
    });

    // Corridors + Blaze spawner room + Nether wart stairs
    let corr_bb = rotated_box(bx + 6, by + 2, bz + 19, 5, 7, 15, Rotation::None);
    pieces.push(StructurePiece::Procedural {
        bounding_box: corr_bb,
        kind: ProceduralPieceKind::NetherFortressCorridor {
            len: 15,
            has_chest: true,
        },
        rotation: Rotation::None,
        ground_level_delta: 0,
    });

    let blaze_bb = rotated_box(bx + 19, by + 2, bz + 5, 7, 9, 7, Rotation::Clockwise90);
    pieces.push(StructurePiece::Procedural {
        bounding_box: blaze_bb,
        kind: ProceduralPieceKind::NetherFortressBlazeRoom,
        rotation: Rotation::Clockwise90,
        ground_level_delta: 0,
    });

    let wart_bb = rotated_box(
        bx - 13,
        by,
        bz + 3,
        13,
        14,
        13,
        Rotation::CounterClockwise90,
    );
    pieces.push(StructurePiece::Procedural {
        bounding_box: wart_bb,
        kind: ProceduralPieceKind::NetherFortressWartStairs,
        rotation: Rotation::CounterClockwise90,
        ground_level_delta: 0,
    });

    pieces
}

pub fn build_igloo(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let rot = Rotation::random(rng);
    let origin = [chunk_pos.x << 4, surface_y - 1, chunk_pos.z << 4];
    let has_basement = rng.next_double() < 0.5;
    if let Some(top_id) = pick_template("minecraft:igloo/top") {
        let bb = template_bounding_box(top_id, origin, rot, Mirror::None, [0, 0, 0]);
        pieces.push(StructurePiece::Template {
            template_id: top_id,
            pos: origin,
            rotation: rot,
            mirror: Mirror::None,
            pivot: [0, 0, 0],
            processor_list: ProcessorListId(6), // minecraft:empty
            legacy: false,
            liquid_settings: LiquidSettings::ApplyWaterlogging,
            palette_index: 0,
            ground_level_delta: 0,
            projection: Projection::Rigid,
            bounding_box: bb,
            junctions: Vec::new(),
            ruined_portal_props: None,
        });
    }
    if has_basement {
        if let Some(mid_id) = pick_template("minecraft:igloo/middle") {
            let mid_pos = [origin[0], origin[1] - 3, origin[2]];
            let bb = template_bounding_box(mid_id, mid_pos, rot, Mirror::None, [0, 0, 0]);
            pieces.push(StructurePiece::Template {
                template_id: mid_id,
                pos: mid_pos,
                rotation: rot,
                mirror: Mirror::None,
                pivot: [0, 0, 0],
                processor_list: ProcessorListId(6),
                legacy: false,
                liquid_settings: LiquidSettings::ApplyWaterlogging,
                palette_index: 0,
                ground_level_delta: 0,
                projection: Projection::Rigid,
                bounding_box: bb,
                junctions: Vec::new(),
                ruined_portal_props: None,
            });
        }
        if let Some(bot_id) = pick_template("minecraft:igloo/bottom") {
            let bot_pos = [origin[0], origin[1] - 12, origin[2]];
            let bb = template_bounding_box(bot_id, bot_pos, rot, Mirror::None, [0, 0, 0]);
            pieces.push(StructurePiece::Template {
                template_id: bot_id,
                pos: bot_pos,
                rotation: rot,
                mirror: Mirror::None,
                pivot: [0, 0, 0],
                processor_list: ProcessorListId(6),
                legacy: false,
                liquid_settings: LiquidSettings::ApplyWaterlogging,
                palette_index: 0,
                ground_level_delta: 0,
                projection: Projection::Rigid,
                bounding_box: bb,
                junctions: Vec::new(),
                ruined_portal_props: None,
            });
        }
    }
    pieces
}

const SHIPWRECK_OCEAN: &[&str] = &[
    "minecraft:shipwreck/with_mast",
    "minecraft:shipwreck/upsidedown_full",
    "minecraft:shipwreck/upsidedown_fronthalf",
    "minecraft:shipwreck/upsidedown_backhalf",
    "minecraft:shipwreck/sideways_full",
    "minecraft:shipwreck/sideways_fronthalf",
    "minecraft:shipwreck/sideways_backhalf",
    "minecraft:shipwreck/rightsideup_full",
    "minecraft:shipwreck/rightsideup_fronthalf",
    "minecraft:shipwreck/rightsideup_backhalf",
    "minecraft:shipwreck/with_mast_degraded",
    "minecraft:shipwreck/upsidedown_full_degraded",
    "minecraft:shipwreck/upsidedown_fronthalf_degraded",
    "minecraft:shipwreck/upsidedown_backhalf_degraded",
    "minecraft:shipwreck/sideways_full_degraded",
    "minecraft:shipwreck/sideways_fronthalf_degraded",
    "minecraft:shipwreck/sideways_backhalf_degraded",
    "minecraft:shipwreck/rightsideup_full_degraded",
    "minecraft:shipwreck/rightsideup_fronthalf_degraded",
    "minecraft:shipwreck/rightsideup_backhalf_degraded",
];

const SHIPWRECK_BEACHED: &[&str] = &[
    "minecraft:shipwreck/with_mast",
    "minecraft:shipwreck/sideways_full",
    "minecraft:shipwreck/sideways_fronthalf",
    "minecraft:shipwreck/sideways_backhalf",
    "minecraft:shipwreck/rightsideup_full",
    "minecraft:shipwreck/rightsideup_fronthalf",
    "minecraft:shipwreck/rightsideup_backhalf",
    "minecraft:shipwreck/with_mast_degraded",
    "minecraft:shipwreck/rightsideup_full_degraded",
    "minecraft:shipwreck/rightsideup_fronthalf_degraded",
    "minecraft:shipwreck/rightsideup_backhalf_degraded",
];

pub fn build_shipwreck(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    is_beached: bool,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let list = if is_beached {
        SHIPWRECK_BEACHED
    } else {
        SHIPWRECK_OCEAN
    };
    let name = list[rng.next_int_bound(list.len() as i32) as usize];
    let Some(tid) = pick_template(name) else {
        return Vec::new();
    };
    let rot = Rotation::random(rng);
    let y = if is_beached {
        surface_y - 5 + rng.next_int_bound(4)
    } else {
        surface_y - 2
    };
    let origin = [chunk_pos.x << 4, y, chunk_pos.z << 4];
    let pal_count = template_shard_data(tid).map_or(1, |s| usize::from(s.entry.pal_count).max(1));
    let pal_idx = rng.next_int_bound(pal_count as i32) as usize;
    let bb = template_bounding_box(tid, origin, rot, Mirror::None, [4, 0, 4]);
    vec![StructurePiece::Template {
        template_id: tid,
        pos: origin,
        rotation: rot,
        mirror: Mirror::None,
        pivot: [4, 0, 4],
        processor_list: ProcessorListId(6),
        legacy: false,
        liquid_settings: LiquidSettings::ApplyWaterlogging,
        palette_index: pal_idx,
        ground_level_delta: 0,
        projection: Projection::Rigid,
        bounding_box: bb,
        junctions: Vec::new(),
        ruined_portal_props: None,
    }]
}

const RUINS_WARM: &[&str] = &[
    "minecraft:underwater_ruin/warm_4",
    "minecraft:underwater_ruin/warm_5",
    "minecraft:underwater_ruin/warm_6",
    "minecraft:underwater_ruin/warm_7",
    "minecraft:underwater_ruin/warm_1",
    "minecraft:underwater_ruin/warm_2",
    "minecraft:underwater_ruin/warm_3",
    "minecraft:underwater_ruin/warm_8",
];

const RUINS_COLD_BIG: &[&str] = &[
    "minecraft:underwater_ruin/big_brick_1",
    "minecraft:underwater_ruin/big_brick_2",
    "minecraft:underwater_ruin/big_brick_3",
    "minecraft:underwater_ruin/big_brick_8",
    "minecraft:underwater_ruin/big_mossy_1",
    "minecraft:underwater_ruin/big_mossy_2",
    "minecraft:underwater_ruin/big_mossy_3",
    "minecraft:underwater_ruin/big_mossy_8",
    "minecraft:underwater_ruin/big_cracked_1",
    "minecraft:underwater_ruin/big_cracked_2",
    "minecraft:underwater_ruin/big_cracked_3",
    "minecraft:underwater_ruin/big_cracked_8",
];

const RUINS_COLD_SMALL: &[&str] = &[
    "minecraft:underwater_ruin/brick_1",
    "minecraft:underwater_ruin/brick_2",
    "minecraft:underwater_ruin/brick_3",
    "minecraft:underwater_ruin/brick_4",
    "minecraft:underwater_ruin/brick_5",
    "minecraft:underwater_ruin/brick_6",
    "minecraft:underwater_ruin/brick_7",
    "minecraft:underwater_ruin/brick_8",
    "minecraft:underwater_ruin/mossy_1",
    "minecraft:underwater_ruin/mossy_2",
    "minecraft:underwater_ruin/mossy_3",
    "minecraft:underwater_ruin/cracked_1",
    "minecraft:underwater_ruin/cracked_2",
    "minecraft:underwater_ruin/cracked_3",
];

pub fn build_ocean_ruin(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    temp: OceanRuinTemp,
    large_prob: f32,
    cluster_prob: f32,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let is_large = rng.next_float() < large_prob;
    let pick_ruin = |rng: &mut WorldgenRandom, large: bool| -> Option<TemplateId> {
        let pool = match (temp, large) {
            (OceanRuinTemp::Warm, _) => RUINS_WARM,
            (OceanRuinTemp::Cold, true) => RUINS_COLD_BIG,
            (OceanRuinTemp::Cold, false) => RUINS_COLD_SMALL,
        };
        pick_template(pool[rng.next_int_bound(pool.len() as i32) as usize])
    };
    let origin = [chunk_pos.x << 4, surface_y - 1, chunk_pos.z << 4];
    let rot = Rotation::random(rng);
    if let Some(tid) = pick_ruin(rng, is_large) {
        let bb = template_bounding_box(tid, origin, rot, Mirror::None, [0, 0, 0]);
        pieces.push(StructurePiece::Template {
            template_id: tid,
            pos: origin,
            rotation: rot,
            mirror: Mirror::None,
            pivot: [0, 0, 0],
            processor_list: ProcessorListId(6),
            legacy: false,
            liquid_settings: LiquidSettings::ApplyWaterlogging,
            palette_index: 0,
            ground_level_delta: 0,
            projection: Projection::Rigid,
            bounding_box: bb,
            junctions: Vec::new(),
            ruined_portal_props: None,
        });
    }
    if is_large && rng.next_float() < cluster_prob {
        let cluster_cnt = 4 + rng.next_int_bound(4);
        for _ in 0..cluster_cnt {
            if let Some(tid) = pick_ruin(rng, false) {
                let dx = rng.next_int_between_inclusive(-14, 14);
                let dz = rng.next_int_between_inclusive(-14, 14);
                let sub_pos = [origin[0] + dx, origin[1], origin[2] + dz];
                let sub_rot = Rotation::random(rng);
                let bb = template_bounding_box(tid, sub_pos, sub_rot, Mirror::None, [0, 0, 0]);
                pieces.push(StructurePiece::Template {
                    template_id: tid,
                    pos: sub_pos,
                    rotation: sub_rot,
                    mirror: Mirror::None,
                    pivot: [0, 0, 0],
                    processor_list: ProcessorListId(6),
                    legacy: false,
                    liquid_settings: LiquidSettings::ApplyWaterlogging,
                    palette_index: 0,
                    ground_level_delta: 0,
                    projection: Projection::Rigid,
                    bounding_box: bb,
                    junctions: Vec::new(),
                    ruined_portal_props: None,
                });
            }
        }
    }
    pieces
}

const RUINED_PORTALS: &[&str] = &[
    "minecraft:ruined_portal/portal_1",
    "minecraft:ruined_portal/portal_2",
    "minecraft:ruined_portal/portal_3",
    "minecraft:ruined_portal/portal_4",
    "minecraft:ruined_portal/portal_5",
    "minecraft:ruined_portal/portal_6",
    "minecraft:ruined_portal/portal_7",
    "minecraft:ruined_portal/portal_8",
    "minecraft:ruined_portal/portal_9",
    "minecraft:ruined_portal/portal_10",
];
const RUINED_GIANT_PORTALS: &[&str] = &[
    "minecraft:ruined_portal/giant_portal_1",
    "minecraft:ruined_portal/giant_portal_2",
    "minecraft:ruined_portal/giant_portal_3",
];

pub fn build_ruined_portal(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    setup_start: u16,
    setup_len: u16,
    biome: BiomeId,
    heights: [i32; 3],
) -> Vec<StructurePiece> {
    let [sea_level, min_y, surface_y] = heights;
    let setups =
        &RUINED_PORTAL_SETUPS[usize::from(setup_start)..usize::from(setup_start + setup_len)];
    if setups.is_empty() {
        return Vec::new();
    }
    let chosen = if setups.len() == 1 {
        setups[0]
    } else {
        let total: f32 = setups.iter().map(|s| f32::from_bits(s.weight_bits)).sum();
        let mut pick = rng.next_float() * total;
        let mut sel = setups[0];
        for &s in setups {
            pick -= f32::from_bits(s.weight_bits);
            if pick <= 0.0 {
                sel = s;
                break;
            }
        }
        sel
    };

    let air_prob = f32::from_bits(chosen.air_pocket_prob_bits);
    let air_pocket = if air_prob <= 0.0 {
        false
    } else if air_prob >= 1.0 {
        true
    } else {
        rng.next_float() < air_prob
    };

    let name = if rng.next_float() < 0.05 {
        RUINED_GIANT_PORTALS[rng.next_int_bound(RUINED_GIANT_PORTALS.len() as i32) as usize]
    } else {
        RUINED_PORTALS[rng.next_int_bound(RUINED_PORTALS.len() as i32) as usize]
    };
    let Some(tid) = pick_template(name) else {
        return Vec::new();
    };
    let rot = Rotation::random(rng);
    let mirror = if rng.next_float() < 0.5 {
        Mirror::None
    } else {
        Mirror::FrontBack
    };
    let sz = template_shard_data(tid).map_or([8, 8, 8], |s| s.entry.size);
    let y_span = i32::from(sz[1]);
    let y = match chosen.placement {
        RuinedPortalPlacement::InNether => {
            if air_pocket {
                rng.next_int_between_inclusive(32, 100)
            } else if rng.next_float() < 0.5 {
                rng.next_int_between_inclusive(27, 29)
            } else {
                rng.next_int_between_inclusive(29, 100)
            }
        }
        RuinedPortalPlacement::InMountain => {
            let max_y = (surface_y - y_span).max(70);
            rng.next_int_between_inclusive(70, max_y)
        }
        RuinedPortalPlacement::Underground => {
            let lo = min_y + 15;
            let hi = (surface_y - y_span).max(lo);
            rng.next_int_between_inclusive(lo, hi)
        }
        RuinedPortalPlacement::PartlyBuried => {
            surface_y - y_span + rng.next_int_between_inclusive(2, 8)
        }
        RuinedPortalPlacement::OnLandSurface | RuinedPortalPlacement::OnOceanFloor => surface_y - 1,
    };
    let origin = [chunk_pos.x << 4, y, chunk_pos.z << 4];
    let pivot = [i32::from(sz[0]) / 2, 0, i32::from(sz[2]) / 2];
    let bb = template_bounding_box(tid, origin, rot, mirror, pivot);
    let is_cold = chosen.can_be_cold
        && cold_enough_to_snow(biome, origin[0], origin[1], origin[2], sea_level);

    vec![StructurePiece::Template {
        template_id: tid,
        pos: origin,
        rotation: rot,
        mirror,
        pivot,
        processor_list: ProcessorListId(6),
        legacy: false,
        liquid_settings: LiquidSettings::ApplyWaterlogging,
        palette_index: 0,
        ground_level_delta: 0,
        projection: Projection::Rigid,
        bounding_box: bb,
        junctions: Vec::new(),
        ruined_portal_props: Some(RuinedPortalProps {
            mossiness: f32::from_bits(chosen.mossiness_bits),
            air_pocket,
            overgrown: chosen.overgrown,
            vines: chosen.vines,
            is_cold,
            replace_with_blackstone: chosen.replace_with_blackstone,
        }),
    }]
}

const NETHER_FOSSILS: &[&str] = &[
    "minecraft:nether_fossils/fossil_1",
    "minecraft:nether_fossils/fossil_2",
    "minecraft:nether_fossils/fossil_3",
    "minecraft:nether_fossils/fossil_4",
    "minecraft:nether_fossils/fossil_5",
    "minecraft:nether_fossils/fossil_6",
    "minecraft:nether_fossils/fossil_7",
    "minecraft:nether_fossils/fossil_8",
    "minecraft:nether_fossils/fossil_9",
    "minecraft:nether_fossils/fossil_10",
    "minecraft:nether_fossils/fossil_11",
    "minecraft:nether_fossils/fossil_12",
    "minecraft:nether_fossils/fossil_13",
    "minecraft:nether_fossils/fossil_14",
];

pub fn build_nether_fossil(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    height_provider: StaticHeightProvider,
    min_y: i32,
    gen_height: i32,
    sea_level: i32,
) -> Vec<StructurePiece> {
    let bx = (chunk_pos.x << 4) + rng.next_int_bound(16);
    let bz = (chunk_pos.z << 4) + rng.next_int_bound(16);
    let y =
        eval_height_provider(height_provider, rng, min_y, gen_height, sea_level).max(sea_level + 1);
    let name = NETHER_FOSSILS[rng.next_int_bound(NETHER_FOSSILS.len() as i32) as usize];
    let Some(tid) = pick_template(name) else {
        return Vec::new();
    };
    let rot = Rotation::random(rng);
    let origin = [bx, y, bz];
    let bb = template_bounding_box(tid, origin, rot, Mirror::None, [0, 0, 0]);
    vec![StructurePiece::Template {
        template_id: tid,
        pos: origin,
        rotation: rot,
        mirror: Mirror::None,
        pivot: [0, 0, 0],
        processor_list: ProcessorListId(6),
        legacy: false,
        liquid_settings: LiquidSettings::ApplyWaterlogging,
        palette_index: 0,
        ground_level_delta: 0,
        projection: Projection::Rigid,
        bounding_box: bb,
        junctions: Vec::new(),
        ruined_portal_props: None,
    }]
}

pub fn build_end_city(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Option<Vec<StructurePiece>> {
    if surface_y < 60 {
        return None;
    }
    let mut pieces = Vec::new();
    let rot = Rotation::random(rng);
    let origin = [(chunk_pos.x << 4) + 7, surface_y, (chunk_pos.z << 4) + 7];
    let mut add_part = |name: &str, offset: [i32; 3], r: Rotation| {
        if let Some(tid) = pick_template(name) {
            let roff = transform_relative_pos(offset, Mirror::None, rot, [0, 0, 0]);
            let pos = [
                origin[0] + roff[0],
                origin[1] + roff[1],
                origin[2] + roff[2],
            ];
            let bb = template_bounding_box(tid, pos, r, Mirror::None, [0, 0, 0]);
            pieces.push(StructurePiece::Template {
                template_id: tid,
                pos,
                rotation: r,
                mirror: Mirror::None,
                pivot: [0, 0, 0],
                processor_list: ProcessorListId(6),
                legacy: false,
                liquid_settings: LiquidSettings::ApplyWaterlogging,
                palette_index: 0,
                ground_level_delta: 0,
                projection: Projection::Rigid,
                bounding_box: bb,
                junctions: Vec::new(),
                ruined_portal_props: None,
            });
        }
    };
    add_part("minecraft:end_city/base_floor", [0, 0, 0], rot);
    add_part("minecraft:end_city/second_floor_1", [-1, 4, -1], rot);
    add_part("minecraft:end_city/third_floor_1", [-1, 8, -1], rot);
    add_part("minecraft:end_city/tower_base", [3, 12, 3], rot);
    add_part("minecraft:end_city/tower_piece", [3, 16, 3], rot);
    add_part("minecraft:end_city/tower_top", [1, 20, 1], rot);
    if rng.next_int_bound(3) == 0 {
        add_part("minecraft:end_city/bridge_piece", [10, 12, 3], rot);
        add_part("minecraft:end_city/ship", [18, 10, -2], rot);
    }
    Some(pieces)
}

pub fn build_woodland_mansion(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Option<Vec<StructurePiece>> {
    if surface_y < 60 {
        return None;
    }
    let mut pieces = Vec::new();
    let rot = Rotation::random(rng);
    let origin = [(chunk_pos.x << 4) + 7, surface_y, (chunk_pos.z << 4) + 7];
    let parts = [
        ("minecraft:woodland_mansion/entrance", [0, 0, 0]),
        ("minecraft:woodland_mansion/1x1_a1", [16, 0, 0]),
        ("minecraft:woodland_mansion/1x1_b1", [0, 0, 16]),
        ("minecraft:woodland_mansion/1x2_s1", [16, 0, 16]),
        ("minecraft:woodland_mansion/2x2_a1", [0, 7, 0]),
        ("minecraft:woodland_mansion/roof", [0, 14, 0]),
    ];
    for &(name, off) in &parts {
        if let Some(tid) = pick_template(name) {
            let roff = transform_relative_pos(off, Mirror::None, rot, [0, 0, 0]);
            let p = [
                origin[0] + roff[0],
                origin[1] + roff[1],
                origin[2] + roff[2],
            ];
            let bb = template_bounding_box(tid, p, rot, Mirror::None, [0, 0, 0]);
            pieces.push(StructurePiece::Template {
                template_id: tid,
                pos: p,
                rotation: rot,
                mirror: Mirror::None,
                pivot: [0, 0, 0],
                processor_list: ProcessorListId(6),
                legacy: false,
                liquid_settings: LiquidSettings::ApplyWaterlogging,
                palette_index: 0,
                ground_level_delta: 0,
                projection: Projection::Rigid,
                bounding_box: bb,
                junctions: Vec::new(),
                ruined_portal_props: None,
            });
        }
    }
    Some(pieces)
}

// ---------------------------------------------------------------------------
// 2. Procedural Piece Rasterizer
// ---------------------------------------------------------------------------

#[inline]
fn weathered_stone(
    x: i32,
    y: i32,
    z: i32,
    main_st: VanillaBlockState,
    alt_st: VanillaBlockState,
    alt_chance_pct: u32,
) -> VanillaBlockState {
    let h = ((x.wrapping_mul(73856093)) ^ (y.wrapping_mul(19349663)) ^ (z.wrapping_mul(83492791)))
        as u32;
    if (h % 100) < alt_chance_pct {
        alt_st
    } else {
        main_st
    }
}

pub fn place_procedural_piece(
    kind: ProceduralPieceKind,
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    if !bb.intersects(clip) {
        return;
    }
    match kind {
        ProceduralPieceKind::BuriedTreasure => {
            let chest = bstate("chest");
            let sand = bstate("sand");
            let sandstone = bstate("sandstone");
            let x = bb.min_x;
            let z = bb.min_z;
            if x >= clip.min_x && x <= clip.max_x && z >= clip.min_z && z <= clip.max_z {
                let mut surface_y = 62_i32;
                let top_scan = clip.max_y.min(128);
                let bot_scan = clip.min_y.max(-60);
                for y in (bot_scan..=top_scan).rev() {
                    let st = sink.get_block(x, y, z);
                    if !blocks::is_air(st) && blocks::is_solid(st) {
                        surface_y = y;
                        break;
                    }
                }
                let mut chest_y = surface_y;
                for depth in 0..4 {
                    let cy = surface_y - depth;
                    if cy <= bot_scan {
                        break;
                    }
                    let below = sink.get_block(x, cy - 1, z);
                    let below_name = blocks::state_to_block(below)
                        .and_then(blocks::block_meta)
                        .map(|m| m.name);
                    chest_y = cy;
                    if matches!(
                        below_name,
                        Some(
                            "stone"
                                | "sandstone"
                                | "diorite"
                                | "granite"
                                | "andesite"
                                | "deepslate"
                        )
                    ) {
                        break;
                    }
                }
                if clip.contains(x, chest_y, z) {
                    let cur = sink.get_block(x, chest_y, z);
                    let has_adj_water = [
                        sink.get_block(x, chest_y + 1, z),
                        sink.get_block(x - 1, chest_y, z),
                        sink.get_block(x + 1, chest_y, z),
                        sink.get_block(x, chest_y, z - 1),
                        sink.get_block(x, chest_y, z + 1),
                    ]
                    .into_iter()
                    .any(|st| blocks::fluid_at(st).is_some())
                        || blocks::fluid_at(cur).is_some();
                    let placed_chest = if has_adj_water {
                        blocks::with_waterlogged(chest, true).unwrap_or(chest)
                    } else {
                        chest
                    };
                    sink.set_block(x, chest_y, z, placed_chest);
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [x, chest_y, z],
                        loot_table: "minecraft:chests/buried_treasure",
                        seed: rng.next_long(),
                    });
                    // Seal exposed sides/top with sand or sandstone per BuriedTreasurePiece
                    for (nx, ny, nz, cover) in [
                        (x, chest_y + 1, z, sand),
                        (x - 1, chest_y, z, sandstone),
                        (x + 1, chest_y, z, sandstone),
                        (x, chest_y, z - 1, sandstone),
                        (x, chest_y, z + 1, sandstone),
                    ] {
                        let nb = sink.get_block(nx, ny, nz);
                        if blocks::is_air(nb) || blocks::fluid_at(nb).is_some() {
                            sink.set_block(nx, ny, nz, cover);
                        }
                    }
                }
            }
        }
        ProceduralPieceKind::DesertPyramid => {
            let sandstone = bstate("sandstone");
            let cut = bstate("cut_sandstone");
            let chiseled = bstate("chiseled_sandstone");
            let orange = bstate("orange_terracotta");
            let blue = bstate("blue_terracotta");
            let sand = bstate("sand");
            let susp_sand = bstate("suspicious_sand");
            let air = VanillaBlockState::AIR;
            let tnt = bstate("tnt");
            let plate = bstate("stone_pressure_plate");
            let chest = bstate("chest");

            // Foundation down to y=0 + main floor at y=4
            fill_box(
                sink, bb, clip, 0, 0, 0, 20, 4, 20, rot, sandstone, sandstone,
            );
            // Stepped pyramid roof walls (y=4..=13)
            for step in 0..10 {
                fill_box(
                    sink,
                    bb,
                    clip,
                    step,
                    4 + step,
                    step,
                    20 - step,
                    4 + step,
                    20 - step,
                    rot,
                    sandstone,
                    air,
                );
            }
            // Central skylight opening (y=11..=14)
            fill_box(sink, bb, clip, 9, 10, 9, 11, 14, 11, rot, air, air);
            // Twin front towers (0..=4 and 16..=20)
            for tx in [0_i32, 16_i32] {
                fill_box(sink, bb, clip, tx, 4, 0, tx + 4, 9, 4, rot, sandstone, air);
                for x in tx..=(tx + 4) {
                    set_local(sink, bb, clip, rot, x, 7, 0, cut);
                }
                // Orange terracotta + chiseled glyph facade on front towers
                set_local(sink, bb, clip, rot, tx + 2, 5, 0, orange);
                set_local(sink, bb, clip, rot, tx + 2, 6, 0, chiseled);
                set_local(sink, bb, clip, rot, tx + 2, 8, 0, orange);
                set_local(sink, bb, clip, rot, tx + 1, 7, 0, orange);
                set_local(sink, bb, clip, rot, tx + 3, 7, 0, orange);
                // Tower doorways into main hall
                fill_box(sink, bb, clip, tx + 2, 5, 4, tx + 2, 6, 4, rot, air, air);
                set_local(sink, bb, clip, rot, tx + 2, 5, 0, air);
                set_local(sink, bb, clip, rot, tx + 2, 6, 0, air);
            }
            // Front entrance portal + stairs into hall
            fill_box(sink, bb, clip, 8, 4, 0, 12, 8, 4, rot, sandstone, air);
            fill_box(sink, bb, clip, 9, 5, 0, 11, 7, 4, rot, air, air);
            set_local(sink, bb, clip, rot, 10, 8, 0, chiseled);
            let stair_n = bstate_prop("sandstone_stairs", "facing", "south");
            for x in 8..=12 {
                set_local(sink, bb, clip, rot, x, 4, 0, stair_n);
            }

            // Hollow main chamber + 4 cut_sandstone corner columns
            fill_box(sink, bb, clip, 5, 5, 5, 15, 9, 15, rot, air, air);
            for (px, pz) in [(7, 7), (13, 7), (7, 13), (13, 13)] {
                for py in 5..=9 {
                    set_local(sink, bb, clip, rot, px, py, pz, cut);
                }
            }

            // Terracotta floor pattern at y=4 + underground treasure shaft & TNT pit
            fill_box(sink, bb, clip, 9, 1, 9, 11, 3, 11, rot, cut, air);
            set_local(sink, bb, clip, rot, 10, 4, 10, blue);
            for (ox, oz) in [
                (9, 9),
                (11, 9),
                (9, 11),
                (11, 11),
                (8, 10),
                (12, 10),
                (10, 8),
                (10, 12),
            ] {
                set_local(sink, bb, clip, rot, ox, 4, oz, orange);
            }
            for dx in 9..=11 {
                for dz in 9..=11 {
                    set_local(sink, bb, clip, rot, dx, 0, dz, sandstone);
                    set_local(sink, bb, clip, rot, dx, 1, dz, tnt);
                    set_local(sink, bb, clip, rot, dx, 2, dz, cut);
                }
            }
            set_local(sink, bb, clip, rot, 10, 3, 10, plate);

            // 4 treasure chests around center pressure plate (at y=3 inside pit)
            for (cx, cz, dir) in [
                (9, 10, "east"),
                (11, 10, "west"),
                (10, 9, "south"),
                (10, 11, "north"),
            ] {
                let (wx, wy, wz) = local_to_world(bb, rot, cx, 3, cz);
                if clip.contains(wx, wy, wz) {
                    let oriented = blocks::with_property(chest, "facing", dir).unwrap_or(chest);
                    sink.set_block(wx, wy, wz, rotate_state(oriented, rot, Mirror::None));
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: "minecraft:chests/desert_pyramid",
                        seed: rng.next_long(),
                    });
                }
            }

            // MC 1.20+ / 26.3 archaeology cellar room filled with sand + suspicious_sand
            fill_box(sink, bb, clip, 15, 0, 14, 19, 3, 19, rot, cut, sand);
            for &(sx, sy, sz) in &[(16, 1, 16), (17, 2, 17), (18, 1, 15), (16, 2, 18)] {
                let (wx, wy, wz) = local_to_world(bb, rot, sx, sy, sz);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, susp_sand);
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: "minecraft:archaeology/desert_pyramid",
                        seed: rng.next_long(),
                    });
                }
            }
        }
        ProceduralPieceKind::JungleTemple => {
            let mossy = bstate("mossy_cobblestone");
            let cobble = bstate("cobblestone");
            let chiseled = bstate("chiseled_stone_bricks");
            let chest = bstate("chest");
            let dispenser = bstate_prop("dispenser", "facing", "north");
            let lever = bstate_props("lever", &[("face", "wall"), ("facing", "north")]);
            let tripwire_hook_w = bstate_prop("tripwire_hook", "facing", "east");
            let tripwire_hook_e = bstate_prop("tripwire_hook", "facing", "west");
            let tripwire = bstate("tripwire");
            let redstone = bstate("redstone_wire");
            let piston = bstate_prop("sticky_piston", "facing", "down");
            let vine_s = bstate_prop("vine", "south", "true");
            let air = VanillaBlockState::AIR;

            // Lower floor shell (12x5x15), upper floor (10x4x13), roof spire (6x2x9)
            for y in 0..=4 {
                for z in 0..=14 {
                    for x in 0..=11 {
                        let edge = y == 0 || y == 4 || x == 0 || x == 11 || z == 0 || z == 14;
                        let st = if edge {
                            weathered_stone(x, y, z, cobble, mossy, 40)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }
            for y in 5..=7 {
                for z in 1..=13 {
                    for x in 1..=10 {
                        let edge = y == 7 || x == 1 || x == 10 || z == 1 || z == 13;
                        let st = if edge {
                            weathered_stone(x, y, z, cobble, mossy, 40)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }
            for y in 8..=9 {
                for z in 3..=11 {
                    for x in 3..=8 {
                        let edge = y == 9 || x == 3 || x == 8 || z == 3 || z == 11;
                        let st = if edge {
                            weathered_stone(x, y, z, cobble, mossy, 40)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }

            // Entrance doorway & interior stairs
            fill_box(sink, bb, clip, 5, 1, 0, 6, 3, 0, rot, air, air);
            let stair_s = bstate_prop("cobblestone_stairs", "facing", "south");
            for s in 0..3 {
                set_local(sink, bb, clip, rot, 8, 4 - s, 3 + s, stair_s);
                set_local(sink, bb, clip, rot, 9, 4 - s, 3 + s, stair_s);
            }
            // Decorative vines on facade
            for (vx, vy) in [(2, 3), (3, 2), (9, 3), (4, 6), (7, 6)] {
                set_local(sink, bb, clip, rot, vx, vy, 0, vine_s);
            }

            // Arrow trap corridor with tripwire + 2 dispensers
            set_local(sink, bb, clip, rot, 1, 2, 6, tripwire_hook_w);
            set_local(sink, bb, clip, rot, 2, 2, 6, tripwire);
            set_local(sink, bb, clip, rot, 3, 2, 6, tripwire_hook_e);
            set_local(sink, bb, clip, rot, 4, 2, 6, redstone);
            for (dx, dz) in [(3, 5), (8, 5)] {
                let (wx, wy, wz) = local_to_world(bb, rot, dx, 2, dz);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, rotate_state(dispenser, rot, Mirror::None));
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: "minecraft:chests/jungle_temple_dispenser",
                        seed: rng.next_long(),
                    });
                }
            }

            // 3-lever piston puzzle wall
            for lx in 6..=8 {
                set_local(sink, bb, clip, rot, lx, 2, 13, chiseled);
                set_local(sink, bb, clip, rot, lx, 2, 12, lever);
                set_local(sink, bb, clip, rot, lx, 1, 14, redstone);
            }
            set_local(sink, bb, clip, rot, 5, 3, 11, piston);

            // 2 treasure chests
            for (cx, cz) in [(2, 12), (9, 2)] {
                let (wx, wy, wz) = local_to_world(bb, rot, cx, 1, cz);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, chest);
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: "minecraft:chests/jungle_temple",
                        seed: rng.next_long(),
                    });
                }
            }
        }
        ProceduralPieceKind::SwampHut => {
            let spruce = bstate("spruce_planks");
            let oak_log = bstate("oak_log");
            let fence = bstate("oak_fence");
            let crafting = bstate("crafting_table");
            let cauldron = bstate("cauldron");
            let pot_mush = bstate("potted_red_mushroom");
            let stairs_e = bstate_prop("spruce_stairs", "facing", "east");
            let stairs_w = bstate_prop("spruce_stairs", "facing", "west");
            let stairs_s = bstate_prop("spruce_stairs", "facing", "south");
            let stairs_n = bstate_prop("spruce_stairs", "facing", "north");
            let air = VanillaBlockState::AIR;

            // 4 oak log stilts
            for (sx, sz) in [(1, 2), (5, 2), (1, 7), (5, 7)] {
                for y in 0..=5 {
                    set_local(sink, bb, clip, rot, sx, y, sz, oak_log);
                }
            }
            // Floor + front porch with fence rail & open doorway
            fill_box(sink, bb, clip, 1, 2, 1, 5, 2, 7, rot, spruce, spruce);
            set_local(sink, bb, clip, rot, 1, 3, 1, fence);
            set_local(sink, bb, clip, rot, 5, 3, 1, fence);
            // Hut walls (y=3..=5)
            fill_box(sink, bb, clip, 1, 3, 2, 5, 5, 7, rot, spruce, air);
            // Front doorway + side/back windows
            set_local(sink, bb, clip, rot, 3, 3, 2, air);
            set_local(sink, bb, clip, rot, 3, 4, 2, air);
            set_local(sink, bb, clip, rot, 1, 4, 4, air);
            set_local(sink, bb, clip, rot, 5, 4, 4, air);
            set_local(sink, bb, clip, rot, 3, 4, 7, air);
            // Interior props: potted mushroom on window sill, crafting table, cauldron
            set_local(sink, bb, clip, rot, 1, 4, 5, pot_mush);
            set_local(sink, bb, clip, rot, 4, 3, 6, crafting);
            set_local(sink, bb, clip, rot, 2, 3, 6, cauldron);

            // Pitched spruce stair eaves & roof
            fill_box(sink, bb, clip, 1, 6, 2, 5, 6, 7, rot, spruce, spruce);
            for z in 1..=8 {
                set_local(sink, bb, clip, rot, 0, 5, z, stairs_e);
                set_local(sink, bb, clip, rot, 6, 5, z, stairs_w);
            }
            for x in 1..=5 {
                set_local(sink, bb, clip, rot, x, 5, 1, stairs_s);
                set_local(sink, bb, clip, rot, x, 5, 8, stairs_n);
            }

            // Spawn Witch + Black Cat inside hut
            let (wx, wy, wz) = local_to_world(bb, rot, 3, 3, 5);
            if clip.contains(wx, wy, wz) {
                sink.add_entity(PlacedEntityMeta {
                    pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
                    entity_id: "minecraft:witch",
                    yaw: 0.0,
                    pitch: 0.0,
                    item: None,
                    persistent: true,
                });
                sink.add_entity(PlacedEntityMeta {
                    pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
                    entity_id: "minecraft:cat",
                    yaw: 0.0,
                    pitch: 0.0,
                    item: None,
                    persistent: true,
                });
            }
        }
        ProceduralPieceKind::OceanMonument => {
            let prismarine = bstate("prismarine");
            let bricks = bstate("prismarine_bricks");
            let dark = bstate("dark_prismarine");
            let lantern = bstate("sea_lantern");
            let gold = bstate("gold_block");
            let water = bstate("water");

            // Authentic stepped silhouette, courtyard, interior flooded chambers, gold treasure vault (bounded to clip!)
            let min_x = bb.min_x.max(clip.min_x);
            let max_x = bb.max_x.min(clip.max_x);
            let min_y = bb.min_y.max(clip.min_y);
            let max_y = bb.max_y.min(clip.max_y);
            let min_z = bb.min_z.max(clip.min_z);
            let max_z = bb.max_z.min(clip.max_z);
            for wy in min_y..=max_y {
                let ly = wy - bb.min_y;
                for wz in min_z..=max_z {
                    let lz = wz - bb.min_z;
                    for wx in min_x..=max_x {
                        let lx = wx - bb.min_x;

                        // Footprint profile by elevation (wings lower, central penthouse highest)
                        let in_wings = (lx <= 21 || lx >= 36) && ly <= 12;
                        let in_center =
                            (14..=43).contains(&lx) && (14..=53).contains(&lz) && ly <= 17;
                        let in_penthouse =
                            (21..=36).contains(&lx) && (21..=36).contains(&lz) && ly <= 22;
                        let in_courtyard_arch =
                            (23..=34).contains(&lx) && (0..=14).contains(&lz) && ly <= 1;
                        if !(ly <= 1 || in_wings || in_center || in_penthouse || in_courtyard_arch)
                        {
                            continue;
                        }

                        let st = if (25..=32).contains(&lx)
                            && (25..=32).contains(&lz)
                            && (4..=11).contains(&ly)
                        {
                            // Treasure chamber with dark prismarine vault + 4x3x4 gold block core
                            if (27..=30).contains(&lx)
                                && (27..=30).contains(&lz)
                                && (6..=8).contains(&ly)
                            {
                                gold
                            } else {
                                dark
                            }
                        } else if ly == 0 {
                            bricks
                        } else if (26..=31).contains(&lx)
                            && (14..=16).contains(&lz)
                            && (2..=8).contains(&ly)
                        {
                            // Grand front entrance opening
                            if (lx == 26 || lx == 31) && ly == 8 {
                                lantern
                            } else {
                                water
                            }
                        } else {
                            let is_outer_wall = lx == 0
                                || lx == 57
                                || lz == 0
                                || lz == 57
                                || (ly == 12 && in_wings && !in_center)
                                || (ly == 17 && in_center && !in_penthouse)
                                || (ly == 22 && in_penthouse);
                            if is_outer_wall {
                                if (lx % 7 == 0 && lz % 7 == 0) || (ly == 22 && lx % 4 == 0) {
                                    lantern
                                } else {
                                    prismarine
                                }
                            } else if ly % 5 == 0 {
                                // Horizontal deck dividers with flooded passage openings
                                if (lx % 8).abs_diff(4) <= 1 && (lz % 8).abs_diff(4) <= 1 {
                                    water
                                } else {
                                    bricks
                                }
                            } else if lx % 8 == 0 && lz % 8 == 0 {
                                // Interior dark prismarine pillars with lantern capitals
                                if ly % 5 == 4 { lantern } else { dark }
                            } else {
                                water
                            }
                        };
                        sink.set_block(wx, wy, wz, st);
                    }
                }
            }

            // Spawn 3 Elder Guardians (penthouse, left wing, right wing)
            for (gx, gy, gz) in [(28, 19, 28), (11, 6, 28), (46, 6, 28)] {
                let wx = bb.min_x + gx;
                let wy = bb.min_y + gy;
                let wz = bb.min_z + gz;
                if clip.contains(wx, wy, wz) {
                    sink.add_entity(PlacedEntityMeta {
                        pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
                        entity_id: "minecraft:elder_guardian",
                        yaw: 0.0,
                        pitch: 0.0,
                        item: None,
                        persistent: true,
                    });
                }
            }
        }
        ProceduralPieceKind::StrongholdStart => {
            let stone_bricks = bstate("stone_bricks");
            let mossy = bstate("mossy_stone_bricks");
            let cracked = bstate("cracked_stone_bricks");
            let slab = bstate("smooth_stone_slab");
            let torch = bstate("torch");
            let air = VanillaBlockState::AIR;
            for y in 0..=10 {
                for z in 0..=4 {
                    for x in 0..=4 {
                        let edge = x == 0 || x == 4 || z == 0 || z == 4 || y == 0 || y == 10;
                        let st = if edge {
                            let base = weathered_stone(x, y, z, stone_bricks, mossy, 25);
                            weathered_stone(x + 3, y, z + 5, base, cracked, 15)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }
            // Central pillar + spiral slab stairs
            for y in 1..10 {
                let st = if y % 2 == 0 { stone_bricks } else { mossy };
                set_local(sink, bb, clip, rot, 2, y, 2, st);
                let (sx, sz) = match y % 4 {
                    0 => (1, 1),
                    1 => (3, 1),
                    2 => (3, 3),
                    _ => (1, 3),
                };
                set_local(sink, bb, clip, rot, sx, y, sz, slab);
            }
            set_local(sink, bb, clip, rot, 1, 3, 2, torch);
        }
        ProceduralPieceKind::StrongholdCorridor { len, has_chest } => {
            let stone_bricks = bstate("stone_bricks");
            let mossy = bstate("mossy_stone_bricks");
            let cracked = bstate("cracked_stone_bricks");
            let slab = bstate("smooth_stone_slab");
            let torch = bstate("torch");
            let air = VanillaBlockState::AIR;
            for y in 0..=4 {
                for z in 0..len {
                    for x in 0..=4 {
                        let edge = x == 0 || x == 4 || y == 0 || y == 4;
                        let st = if edge {
                            let base = weathered_stone(x, y, z, stone_bricks, mossy, 25);
                            weathered_stone(x + 7, y, z + 11, base, cracked, 15)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }
            for z in (1..len).step_by(4) {
                set_local(sink, bb, clip, rot, 1, 3, z, torch);
            }
            if has_chest {
                let cz = len / 2;
                set_local(sink, bb, clip, rot, 2, 1, cz, slab);
                let (wx, wy, wz) = local_to_world(bb, rot, 2, 2, cz);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, bstate("chest"));
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: "minecraft:chests/stronghold_corridor",
                        seed: rng.next_long(),
                    });
                }
            }
        }
        ProceduralPieceKind::StrongholdLibrary { tall } => {
            let stone_bricks = bstate("stone_bricks");
            let mossy = bstate("mossy_stone_bricks");
            let planks = bstate("oak_planks");
            let fence = bstate("oak_fence");
            let ladder = bstate_prop("ladder", "facing", "south");
            let bookshelf = bstate("bookshelf");
            let torch = bstate("torch");
            let cobweb = bstate("cobweb");
            let air = VanillaBlockState::AIR;
            let h = if tall { 10 } else { 5 };
            for y in 0..=h {
                for z in 0..=14 {
                    for x in 0..=13 {
                        let edge = x == 0 || x == 13 || z == 0 || z == 14 || y == 0 || y == h;
                        let st = if edge {
                            weathered_stone(x, y, z, stone_bricks, mossy, 25)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }
            for y in 1..h {
                for z in 2..=12 {
                    set_local(sink, bb, clip, rot, 1, y, z, bookshelf);
                    set_local(sink, bb, clip, rot, 12, y, z, bookshelf);
                    if z % 4 == 0 && (1..h - 1).contains(&y) {
                        set_local(sink, bb, clip, rot, 4, y, z, bookshelf);
                        set_local(sink, bb, clip, rot, 9, y, z, bookshelf);
                    }
                }
            }
            if tall {
                // Upper gallery walkway with central atrium opening & ladder
                for z in 1..=13 {
                    for x in 1..=12 {
                        let gallery = x <= 3 || x >= 10 || z <= 3 || z >= 11;
                        if gallery {
                            set_local(sink, bb, clip, rot, x, 5, z, planks);
                            if x == 3 || x == 10 || z == 3 || z == 11 {
                                set_local(sink, bb, clip, rot, x, 6, z, fence);
                            }
                        }
                    }
                }
                for y in 1..=5 {
                    set_local(sink, bb, clip, rot, 6, y, 2, ladder);
                }
                // Upper gallery chest
                let (ux, uy, uz) = local_to_world(bb, rot, 11, 6, 12);
                if clip.contains(ux, uy, uz) {
                    sink.set_block(ux, uy, uz, bstate("chest"));
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [ux, uy, uz],
                        loot_table: "minecraft:chests/stronghold_library",
                        seed: rng.next_long(),
                    });
                }
            }
            // Hanging chandelier + corner cobwebs
            set_local(sink, bb, clip, rot, 6, h - 1, 7, fence);
            set_local(sink, bb, clip, rot, 6, h - 2, 7, torch);
            set_local(sink, bb, clip, rot, 5, h - 2, 7, torch);
            set_local(sink, bb, clip, rot, 7, h - 2, 7, torch);
            set_local(sink, bb, clip, rot, 2, h - 1, 2, cobweb);
            set_local(sink, bb, clip, rot, 11, h - 1, 12, cobweb);
            let (wx, wy, wz) = local_to_world(bb, rot, 2, 1, 2);
            if clip.contains(wx, wy, wz) {
                sink.set_block(wx, wy, wz, bstate("chest"));
                sink.add_loot_chest(PlacedLootChestMeta {
                    pos: [wx, wy, wz],
                    loot_table: "minecraft:chests/stronghold_library",
                    seed: rng.next_long(),
                });
            }
        }
        ProceduralPieceKind::StrongholdPortalRoom => {
            let stone_bricks = bstate("stone_bricks");
            let mossy = bstate("mossy_stone_bricks");
            let cracked = bstate("cracked_stone_bricks");
            let stairs_n = bstate_prop("stone_brick_stairs", "facing", "north");
            let lava = bstate("lava");
            let bars = bstate("iron_bars");
            let spawner = bstate("spawner");
            let end_portal = bstate("end_portal");
            let air = VanillaBlockState::AIR;

            // 11x8x16 room with weathered bricks
            for y in 0..=7 {
                for z in 0..=15 {
                    for x in 0..=10 {
                        let edge = x == 0 || x == 10 || z == 0 || z == 15 || y == 0 || y == 7;
                        let st = if edge {
                            let base = weathered_stone(x, y, z, stone_bricks, mossy, 25);
                            weathered_stone(x + 5, y, z + 3, base, cracked, 15)
                        } else {
                            air
                        };
                        set_local(sink, bb, clip, rot, x, y, z, st);
                    }
                }
            }
            // Side floor ledges & lava moat
            fill_box(sink, bb, clip, 1, 1, 8, 9, 1, 14, rot, stone_bricks, lava);
            fill_box(sink, bb, clip, 3, 1, 8, 7, 2, 12, rot, stone_bricks, lava);
            // Steps up to portal dais
            for s in 0..3 {
                for x in 4..=6 {
                    set_local(sink, bb, clip, rot, x, 1 + s, 4 + s, stairs_n);
                }
            }
            // Silverfish spawner on dais steps at (5, 3, 6)
            let (sx, sy, sz) = local_to_world(bb, rot, 5, 3, 6);
            if clip.contains(sx, sy, sz) {
                sink.set_block(sx, sy, sz, spawner);
                sink.add_spawner(PlacedSpawnerMeta {
                    pos: [sx, sy, sz],
                    entity_id: "minecraft:silverfish",
                });
            }
            // Iron bars windows
            for y in 2..=4 {
                for z in [5_i32, 6, 10, 11] {
                    set_local(sink, bb, clip, rot, 0, y, z, bars);
                    set_local(sink, bb, clip, rot, 10, y, z, bars);
                }
            }
            // 12-frame End Portal ring at y=3 around center (5, 3, 10) -> x in 3..=7, z in 8..=12
            let mut all_eyes = true;
            let mut place_frame = |lx: i32, lz: i32, facing: &str| {
                let has_eye = rng.next_float() > 0.9;
                if !has_eye {
                    all_eyes = false;
                }
                let eye = if has_eye { "true" } else { "false" };
                let st = bstate_props("end_portal_frame", &[("facing", facing), ("eye", eye)]);
                set_local(sink, bb, clip, rot, lx, 3, lz, st);
            };
            for lx in 4..=6 {
                place_frame(lx, 8, "south");
            }
            for lx in 4..=6 {
                place_frame(lx, 12, "north");
            }
            for lz in 9..=11 {
                place_frame(3, lz, "east");
            }
            for lz in 9..=11 {
                place_frame(7, lz, "west");
            }
            if all_eyes {
                for lx in 4..=6 {
                    for lz in 9..=11 {
                        set_local(sink, bb, clip, rot, lx, 3, lz, end_portal);
                    }
                }
            }
        }
        ProceduralPieceKind::MineshaftRoom => {
            let dirt = bstate("dirt");
            let planks = bstate("oak_planks");
            let air = VanillaBlockState::AIR;
            fill_box(sink, bb, clip, 0, 0, 0, 7, 4, 7, rot, air, air);
            fill_box(sink, bb, clip, 0, 0, 0, 7, 0, 7, rot, dirt, dirt);
            fill_box(sink, bb, clip, 2, 1, 2, 5, 1, 5, rot, planks, planks);
        }
        ProceduralPieceKind::MineshaftCorridor {
            len,
            has_spawner,
            has_chest,
            mesa,
        } => {
            let planks = bstate(if mesa {
                "dark_oak_planks"
            } else {
                "oak_planks"
            });
            let fence = bstate(if mesa { "dark_oak_fence" } else { "oak_fence" });
            let chain = bstate("chain");
            let torch = bstate("torch");
            let rail = bstate("rail");
            let cobweb = bstate("cobweb");
            let air = VanillaBlockState::AIR;

            fill_box(sink, bb, clip, 0, 0, 0, 2, 2, len - 1, rot, air, air);
            for z in 0..len {
                // Support plank floor if suspended over air
                let (fx, fy, fz) = local_to_world(bb, rot, 1, -1, z);
                if clip.contains(fx, fy, fz) && blocks::is_air(sink.get_block(fx, fy, fz)) {
                    for x in 0..=2 {
                        set_local(sink, bb, clip, rot, x, -1, z, planks);
                    }
                }
                set_local(sink, bb, clip, rot, 1, 0, z, rail);
                if z % 5 == 0 {
                    set_local(sink, bb, clip, rot, 0, 0, z, fence);
                    set_local(sink, bb, clip, rot, 0, 1, z, fence);
                    set_local(sink, bb, clip, rot, 2, 0, z, fence);
                    set_local(sink, bb, clip, rot, 2, 1, z, fence);
                    set_local(sink, bb, clip, rot, 0, 2, z, planks);
                    set_local(sink, bb, clip, rot, 1, 2, z, planks);
                    set_local(sink, bb, clip, rot, 2, 2, z, planks);
                    // Chains up to ceiling if solid overhead
                    let (cx, cy, cz) = local_to_world(bb, rot, 1, 3, z);
                    if clip.contains(cx, cy, cz) && blocks::is_air(sink.get_block(cx, cy, cz)) {
                        set_local(sink, bb, clip, rot, 0, 3, z, chain);
                        set_local(sink, bb, clip, rot, 2, 3, z, chain);
                    }
                    if z % 10 == 0 {
                        set_local(sink, bb, clip, rot, 1, 1, z, torch);
                    }
                } else if rng.next_int_bound(6) == 0 {
                    set_local(sink, bb, clip, rot, 1, 2, z, cobweb);
                }
            }
            if has_spawner {
                let (wx, wy, wz) = local_to_world(bb, rot, 1, 1, len / 2);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, bstate("spawner"));
                    sink.add_spawner(PlacedSpawnerMeta {
                        pos: [wx, wy, wz],
                        entity_id: "minecraft:cave_spider",
                    });
                }
            }
            if has_chest {
                let (wx, wy, wz) = local_to_world(bb, rot, 1, 0, (len / 2 + 2).min(len - 1));
                if clip.contains(wx, wy, wz) {
                    sink.add_entity(PlacedEntityMeta {
                        pos: [
                            f64::from(wx) + 0.5,
                            f64::from(wy) + 0.0625,
                            f64::from(wz) + 0.5,
                        ],
                        entity_id: "minecraft:chest_minecart",
                        yaw: 0.0,
                        pitch: 0.0,
                        item: Some("minecraft:chests/abandoned_mineshaft"),
                        persistent: true,
                    });
                }
            }
        }
        ProceduralPieceKind::NetherFortressBridge => {
            let brick = bstate("nether_bricks");
            let fence = bstate("nether_brick_fence");
            let air = VanillaBlockState::AIR;
            // Solid 19x5 cross-bridge deck at y=0..=4 with fenced walkways & 4 downward support pillars
            fill_box(sink, bb, clip, 0, 0, 7, 18, 4, 11, rot, brick, brick);
            fill_box(sink, bb, clip, 7, 0, 0, 11, 4, 18, rot, brick, brick);
            for x in 0..=18 {
                if !(7..=11).contains(&x) {
                    set_local(sink, bb, clip, rot, x, 5, 7, fence);
                    set_local(sink, bb, clip, rot, x, 5, 11, fence);
                }
            }
            for z in 0..=18 {
                if !(7..=11).contains(&z) {
                    set_local(sink, bb, clip, rot, 7, 5, z, fence);
                    set_local(sink, bb, clip, rot, 11, 5, z, fence);
                }
            }
            // Bridge archways & downward support legs
            fill_box(sink, bb, clip, 7, 5, 7, 11, 8, 11, rot, brick, air);
            for (px, pz) in [(7, 7), (11, 7), (7, 11), (11, 11)] {
                let (wx, _, wz) = local_to_world(bb, rot, px, 0, pz);
                for dy in 1..=24 {
                    let wy = bb.min_y - dy;
                    if !clip.contains(wx, wy, wz) {
                        continue;
                    }
                    let cur = sink.get_block(wx, wy, wz);
                    if !blocks::is_air(cur) && blocks::is_solid(cur) {
                        break;
                    }
                    sink.set_block(wx, wy, wz, brick);
                }
            }
        }
        ProceduralPieceKind::NetherFortressCorridor { len, has_chest } => {
            let brick = bstate("nether_bricks");
            let fence = bstate("nether_brick_fence");
            let air = VanillaBlockState::AIR;
            fill_box(sink, bb, clip, 0, 0, 0, 4, 6, len - 1, rot, brick, air);
            // Crenellated fence window openings along both side walls
            for z in (1..len - 1).step_by(2) {
                for y in 2..=3 {
                    set_local(sink, bb, clip, rot, 0, y, z, fence);
                    set_local(sink, bb, clip, rot, 4, y, z, fence);
                }
            }
            if has_chest {
                let (wx, wy, wz) = local_to_world(bb, rot, 1, 1, len / 2);
                if clip.contains(wx, wy, wz) {
                    sink.set_block(wx, wy, wz, bstate("chest"));
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: "minecraft:chests/nether_bridge",
                        seed: rng.next_long(),
                    });
                }
            }
        }
        ProceduralPieceKind::NetherFortressBlazeRoom => {
            let brick = bstate("nether_bricks");
            let fence = bstate("nether_brick_fence");
            let stairs_n = bstate_prop("nether_brick_stairs", "facing", "north");
            let air = VanillaBlockState::AIR;
            fill_box(sink, bb, clip, 0, 0, 0, 6, 4, 6, rot, brick, air);
            // Elevated spawner platform & staircase + fence parapet
            fill_box(sink, bb, clip, 2, 1, 2, 4, 2, 4, rot, brick, brick);
            for x in 2..=4 {
                set_local(sink, bb, clip, rot, x, 1, 0, stairs_n);
                set_local(sink, bb, clip, rot, x, 2, 1, stairs_n);
            }
            for x in 0..=6 {
                for z in 0..=6 {
                    if x == 0 || x == 6 || z == 0 || z == 6 {
                        set_local(sink, bb, clip, rot, x, 5, z, fence);
                    }
                }
            }
            let (wx, wy, wz) = local_to_world(bb, rot, 3, 3, 3);
            if clip.contains(wx, wy, wz) {
                sink.set_block(wx, wy, wz, bstate("spawner"));
                sink.add_spawner(PlacedSpawnerMeta {
                    pos: [wx, wy, wz],
                    entity_id: "minecraft:blaze",
                });
            }
        }
        ProceduralPieceKind::NetherFortressWartStairs => {
            let brick = bstate("nether_bricks");
            let fence = bstate("nether_brick_fence");
            let stairs_s = bstate_prop("nether_brick_stairs", "facing", "south");
            let soul_sand = bstate("soul_sand");
            let wart = bstate_prop("nether_wart", "age", "3");
            let air = VanillaBlockState::AIR;
            fill_box(sink, bb, clip, 0, 0, 0, 12, 13, 12, rot, brick, air);
            // Soul sand planter beds flanking central staircase
            for lx in 2..=4 {
                for lz in 3..=9 {
                    set_local(sink, bb, clip, rot, lx, 1, lz, soul_sand);
                    set_local(sink, bb, clip, rot, lx, 2, lz, wart);
                    set_local(sink, bb, clip, rot, lx + 6, 1, lz, soul_sand);
                    set_local(sink, bb, clip, rot, lx + 6, 2, lz, wart);
                }
            }
            // Central nether brick stairs rising to upper balcony
            for s in 0..7 {
                for lx in 5..=7 {
                    set_local(sink, bb, clip, rot, lx, 1 + s, 2 + s, stairs_s);
                }
            }
            fill_box(sink, bb, clip, 1, 7, 9, 11, 7, 11, rot, brick, brick);
            for lx in 1..=11 {
                set_local(sink, bb, clip, rot, lx, 8, 9, fence);
            }
        }
    }
}
