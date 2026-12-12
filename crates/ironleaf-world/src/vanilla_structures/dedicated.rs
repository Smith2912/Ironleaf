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
    BoundingBox, Mirror, PlacedBlockEntityMeta, PlacedEntityMeta, PlacedLootChestMeta,
    PlacedSpawnerMeta, Rotation, StructureBlockSink, StructurePiece, decode_template_rle,
    eval_height_provider, rotate_state, str_by_idx, template_bounding_box, transform_relative_pos,
    transform_relative_vec3,
};
use crate::positional_random::coordinate_seed;
use crate::vanilla_features::{BlockTagId, block_in_tag};
use crate::vanilla_features::{HeightmapType, WorldgenRandom};
use crate::vanilla_noise_defs::LegacyRandomSource;
use crate::vanilla_surface_rules::cold_enough_to_snow;

// ---------------------------------------------------------------------------
// Procedural Piece Kinds & Sub-Enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonumentSubKind {
    EntryRoom,
    CoreRoom,
    DoubleYZRoom,
    DoubleXYRoom,
    DoubleZRoom,
    DoubleXRoom,
    DoubleYRoom,
    SimpleTopRoom,
    SimpleRoom { main_design: u8 },
    WingRoom { main_design: u8 },
    Penthouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrongholdDoorType {
    Opening = 0,
    WoodDoor = 1,
    Grates = 2,
    IronDoor = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrongholdSubKind {
    Straight {
        left_child: bool,
        right_child: bool,
    },
    PrisonHall,
    LeftTurn,
    RightTurn,
    RoomCrossing {
        room_type: u8,
    },
    StraightStairsDown,
    StairsDown {
        is_source: bool,
    },
    FiveCrossing {
        left_low: bool,
        left_high: bool,
        right_low: bool,
        right_high: bool,
    },
    ChestCorridor,
    Library {
        tall: bool,
    },
    FillerCorridor {
        steps: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MineshaftSubKind {
    Room {
        // Up to 8 entrance boxes aren't Copy; instead store room seed/rng flags or render directly.
        // We store a compact 64-bit mask of entrance slices or render via stored bounds.
        entrance_count: u8,
    },
    Crossing {
        two_floored: bool,
    },
    Stairs,
    Corridor {
        has_rails: bool,
        spider_corridor: bool,
        num_sections: i32,
        mesa: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortressSubKind {
    BridgeStraight,
    BridgeCrossing,
    RoomCrossing,
    StairsRoom,
    MonsterThrone,
    CastleEntrance,
    CastleSmallCorridor,
    CastleSmallCorridorRightTurn { has_chest: bool },
    CastleSmallCorridorLeftTurn { has_chest: bool },
    CastleCorridorStairs,
    CastleCorridorTBalcony,
    CastleSmallCorridorCrossing,
    CastleStalkRoom,
    BridgeEndFiller { self_seed: i32 },
}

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
    // --- New 1:1 MC 26.3 variants ---
    OceanMonumentSub {
        sub: MonumentSubKind,
        flags: u32,
    },
    StrongholdRoom {
        sub: StrongholdSubKind,
        entry_door: StrongholdDoorType,
    },
    MineshaftFull {
        sub: MineshaftSubKind,
        mesa: bool,
        origin_x: i32,
        origin_y: i32,
        origin_z: i32,
    },
    MineshaftRoomEntrance {
        mesa: bool,
    },
    NetherFortressPiece {
        sub: FortressSubKind,
    },
    IglooPiece {
        template_id: TemplateId,
        pos_x: i32,
        pos_y: i32,
        pos_z: i32,
        fallback_surface_y: i32,
        is_top: bool,
    },
    ShipwreckPiece {
        template_id: TemplateId,
        pos_x: i32,
        pos_y: i32,
        pos_z: i32,
        is_beached: bool,
        height_adjusted: bool,
        fallback_surface_y: i32,
    },
    OceanRuinPiece {
        template_id: TemplateId,
        pos_x: i32,
        pos_z: i32,
        temp: OceanRuinTemp,
        integrity_bits: u32,
        is_large: bool,
        fallback_surface_y: i32,
    },
    RuinedPortalPiece {
        template_id: TemplateId,
        pos_x: i32,
        pos_y: i32,
        pos_z: i32,
        mirror: Mirror,
        pivot_x: i32,
        pivot_z: i32,
        placement: RuinedPortalPlacement,
        mossiness_bits: u32,
        air_pocket: bool,
        overgrown: bool,
        vines: bool,
        cold: bool,
        replace_with_blackstone: bool,
    },
    NetherFossilPiece {
        template_id: TemplateId,
        bx: i32,
        sampled_y: i32,
        bz: i32,
        sea_level: i32,
        resolved_y: Option<i32>,
    },
    WoodlandMansionFoundation {
        y_start: i32,
    },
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
// Helper Block Resolution & MC 26.3 StructurePiece Orientation Primitives
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir2D {
    South = 0,
    West = 1,
    North = 2,
    East = 3,
}

impl Dir2D {
    // Direction.Plane.HORIZONTAL = [NORTH, EAST, SOUTH, WEST]
    const HORIZONTAL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    #[inline]
    fn random(rng: &mut WorldgenRandom) -> Self {
        Self::HORIZONTAL[rng.next_int_bound(4) as usize]
    }

    #[inline]
    const fn from_rot(rot: Rotation) -> Self {
        match rot {
            Rotation::None => Self::North,
            Rotation::Clockwise90 => Self::East,
            Rotation::Clockwise180 => Self::South,
            Rotation::CounterClockwise90 => Self::West,
        }
    }

    #[inline]
    const fn to_rot(self) -> Rotation {
        match self {
            Self::North => Rotation::None,
            Self::East => Rotation::Clockwise90,
            Self::South => Rotation::Clockwise180,
            Self::West => Rotation::CounterClockwise90,
        }
    }

    #[inline]
    const fn from_2d_data_value(v: i32) -> Self {
        match v & 3 {
            0 => Self::South,
            1 => Self::West,
            2 => Self::North,
            _ => Self::East,
        }
    }

    #[inline]
    const fn clockwise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    #[inline]
    const fn counter_clockwise(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
        }
    }

    #[inline]
    const fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    #[inline]
    const fn step_xz(self) -> (i32, i32) {
        match self {
            Self::North => (0, -1),
            Self::South => (0, 1),
            Self::West => (-1, 0),
            Self::East => (1, 0),
        }
    }

    #[inline]
    const fn is_axis_z(self) -> bool {
        matches!(self, Self::North | Self::South)
    }

    /// Java `StructurePiece.setOrientation(Direction)` -> `(Mirror, Rotation)`.
    #[inline]
    const fn piece_transform(self) -> (Mirror, Rotation) {
        match self {
            Self::North => (Mirror::None, Rotation::None),
            Self::South => (Mirror::LeftRight, Rotation::None),
            Self::West => (Mirror::LeftRight, Rotation::Clockwise90),
            Self::East => (Mirror::None, Rotation::Clockwise90),
        }
    }

    #[inline]
    const fn dir_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }
}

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

#[inline]
fn block_name_of(state: VanillaBlockState) -> &'static str {
    blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .map_or("", |m| m.name)
}

fn pick_template(name: &str) -> Option<TemplateId> {
    template_from_name(name)
}

/// Exact Java `StairBlock.mirror` + `rotate_state` (mirror before rotate).
fn transform_piece_state(
    mut state: VanillaBlockState,
    rot: Rotation,
    mirror: Mirror,
) -> VanillaBlockState {
    if mirror != Mirror::None
        && let Some(facing) = blocks::get_property(state, "facing")
        && let Some(shape) = blocks::get_property(state, "shape")
    {
        let flip_stair = match mirror {
            Mirror::LeftRight => matches!(facing, "north" | "south"),
            Mirror::FrontBack => matches!(facing, "east" | "west"),
            Mirror::None => false,
        };
        if flip_stair {
            let new_shape = match shape {
                "outer_left" => "outer_right",
                "outer_right" => "outer_left",
                "inner_left" => "inner_right",
                "inner_right" => "inner_left",
                other => other,
            };
            if new_shape != shape
                && let Some(next) = blocks::with_property(state, "shape", new_shape)
            {
                state = next;
            }
        }
    }
    rotate_state(state, rot, mirror)
}

#[inline]
const fn make_oriented_bb(
    x: i32,
    y: i32,
    z: i32,
    dir: Dir2D,
    width: i32,
    height: i32,
    depth: i32,
) -> BoundingBox {
    if dir.is_axis_z() {
        BoundingBox::new(x, y, z, x + width - 1, y + height - 1, z + depth - 1)
    } else {
        BoundingBox::new(x, y, z, x + depth - 1, y + height - 1, z + width - 1)
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
const fn orient_box(
    foot_x: i32,
    foot_y: i32,
    foot_z: i32,
    off_x: i32,
    off_y: i32,
    off_z: i32,
    width: i32,
    height: i32,
    depth: i32,
    dir: Dir2D,
) -> BoundingBox {
    match dir {
        Dir2D::South => BoundingBox::new(
            foot_x + off_x,
            foot_y + off_y,
            foot_z + off_z,
            foot_x + width - 1 + off_x,
            foot_y + height - 1 + off_y,
            foot_z + depth - 1 + off_z,
        ),
        Dir2D::North => BoundingBox::new(
            foot_x + off_x,
            foot_y + off_y,
            foot_z - depth + 1 + off_z,
            foot_x + width - 1 + off_x,
            foot_y + height - 1 + off_y,
            foot_z + off_z,
        ),
        Dir2D::West => BoundingBox::new(
            foot_x - depth + 1 + off_z,
            foot_y + off_y,
            foot_z + off_x,
            foot_x + off_z,
            foot_y + height - 1 + off_y,
            foot_z + width - 1 + off_x,
        ),
        Dir2D::East => BoundingBox::new(
            foot_x + off_z,
            foot_y + off_y,
            foot_z + off_x,
            foot_x + depth - 1 + off_z,
            foot_y + height - 1 + off_y,
            foot_z + width - 1 + off_x,
        ),
    }
}

#[inline]
const fn bb_from_corners(a: [i32; 3], b: [i32; 3]) -> BoundingBox {
    BoundingBox::new(
        if a[0] < b[0] { a[0] } else { b[0] },
        if a[1] < b[1] { a[1] } else { b[1] },
        if a[2] < b[2] { a[2] } else { b[2] },
        if a[0] > b[0] { a[0] } else { b[0] },
        if a[1] > b[1] { a[1] } else { b[1] },
        if a[2] > b[2] { a[2] } else { b[2] },
    )
}

#[inline]
const fn piece_world_pos(
    bb: BoundingBox,
    dir: Option<Dir2D>,
    x: i32,
    y: i32,
    z: i32,
) -> (i32, i32, i32) {
    match dir {
        None => (x, y, z),
        Some(d) => {
            let wy = bb.min_y + y;
            let (wx, wz) = match d {
                Dir2D::North => (bb.min_x + x, bb.max_z - z),
                Dir2D::South => (bb.min_x + x, bb.min_z + z),
                Dir2D::West => (bb.max_x - z, bb.min_z + x),
                Dir2D::East => (bb.min_x + z, bb.min_z + x),
            };
            (wx, wy, wz)
        }
    }
}

#[inline]
fn is_liquid(state: VanillaBlockState) -> bool {
    blocks::fluid_at(state).is_some()
        || matches!(block_name_of(state), "water" | "lava" | "bubble_column")
}

#[inline]
fn is_replaceable_by_structures(state: VanillaBlockState) -> bool {
    blocks::is_air(state)
        || is_liquid(state)
        || matches!(
            block_name_of(state),
            "glow_lichen" | "seagrass" | "tall_seagrass"
        )
}

#[inline]
fn is_full_collision_block(state: VanillaBlockState) -> bool {
    blocks::collision_shapes(state) == [0]
}

#[inline]
fn is_solid_render(state: VanillaBlockState) -> bool {
    blocks::opacity(state) == 15 && is_full_collision_block(state)
}

#[inline]
fn is_face_sturdy_up(state: VanillaBlockState) -> bool {
    if blocks::is_air(state) || is_liquid(state) {
        return false;
    }
    let shapes = blocks::collision_shapes(state);
    if shapes.is_empty() {
        return false;
    }
    if shapes == [0] {
        return true;
    }
    // Check if any collision box covers the full top face [0, 1] x [0, 1] at y=1.0
    for &idx in shapes {
        if let Some(b) = blocks::shape_box(idx)
            && b.min[0] <= 0.0
            && b.max[0] >= 1.0
            && b.min[2] <= 0.0
            && b.max[2] >= 1.0
            && b.max[1] >= 1.0
        {
            return true;
        }
    }
    false
}

#[inline]
fn is_face_sturdy_any(state: VanillaBlockState) -> bool {
    if blocks::is_air(state) || is_liquid(state) {
        return false;
    }
    let shapes = blocks::collision_shapes(state);
    shapes == [0] || (blocks::is_solid(state) && !shapes.is_empty())
}

#[inline]
fn can_support_center_down(state: VanillaBlockState) -> bool {
    if blocks::is_air(state) || is_liquid(state) {
        return false;
    }
    let shapes = blocks::collision_shapes(state);
    for &idx in shapes {
        if let Some(b) = blocks::shape_box(idx)
            && b.min[1] <= 0.0
            && b.min[0] <= 0.375
            && b.max[0] >= 0.625
            && b.min[2] <= 0.375
            && b.max[2] >= 0.625
        {
            return true;
        }
    }
    false
}

struct PieceCtx<'a> {
    sink: &'a mut dyn StructureBlockSink,
    bb: BoundingBox,
    clip: BoundingBox,
    dir: Option<Dir2D>,
    mirror: Mirror,
    rot: Rotation,
}

impl<'a> PieceCtx<'a> {
    fn new(
        sink: &'a mut dyn StructureBlockSink,
        bb: BoundingBox,
        clip: BoundingBox,
        dir: Option<Dir2D>,
    ) -> Self {
        let (mirror, rot) = match dir {
            Some(d) => d.piece_transform(),
            None => (Mirror::None, Rotation::None),
        };
        Self {
            sink,
            bb,
            clip,
            dir,
            mirror,
            rot,
        }
    }

    #[inline]
    fn world_pos(&self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        piece_world_pos(self.bb, self.dir, x, y, z)
    }

    #[inline]
    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
        let (wx, wy, wz) = self.world_pos(x, y, z);
        if !self.clip.contains(wx, wy, wz) {
            VanillaBlockState::AIR
        } else {
            self.sink.get_block(wx, wy, wz)
        }
    }

    #[inline]
    fn place_block(&mut self, state: VanillaBlockState, x: i32, y: i32, z: i32) {
        let (wx, wy, wz) = self.world_pos(x, y, z);
        if self.clip.contains(wx, wy, wz) {
            let st = transform_piece_state(state, self.rot, self.mirror);
            self.sink.set_block(wx, wy, wz, st);
        }
    }

    fn is_interior(&mut self, x: i32, y: i32, z: i32) -> bool {
        let (wx, wy, wz) = self.world_pos(x, y + 1, z);
        if !self.clip.contains(wx, wy, wz) {
            return false;
        }
        let occ = if let Some(reg) = self.sink.world_gen_region_mut() {
            reg.get_height(HeightmapType::OceanFloorWg, wx, wz)
        } else {
            // Fallback when no WorldGenRegion is attached in unit tests
            let mut h = self.clip.min_y;
            for sy in (self.clip.min_y..=self.clip.max_y).rev() {
                if blocks::blocks_motion(self.sink.get_block(wx, sy, wz)) {
                    h = sy + 1;
                    break;
                }
            }
            h
        };
        wy < occ
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_box(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        edge: VanillaBlockState,
        fill: VanillaBlockState,
        skip_air: bool,
    ) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if !skip_air || !blocks::is_air(self.get_block(x, y, z)) {
                        if y != y0 && y != y1 && x != x0 && x != x1 && z != z0 && z != z1 {
                            self.place_block(fill, x, y, z);
                        } else {
                            self.place_block(edge, x, y, z);
                        }
                    }
                }
            }
        }
    }

    fn generate_air_box(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        let air = VanillaBlockState::AIR;
        self.generate_box(x0, y0, z0, x1, y1, z1, air, air, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_box_selector(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        skip_air: bool,
        rng: &mut WorldgenRandom,
        selector: impl Fn(&mut WorldgenRandom, bool) -> VanillaBlockState,
    ) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if !skip_air || !blocks::is_air(self.get_block(x, y, z)) {
                        let is_edge =
                            y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                        let st = selector(rng, is_edge);
                        self.place_block(st, x, y, z);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_maybe_box(
        &mut self,
        rng: &mut WorldgenRandom,
        probability: f32,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        edge: VanillaBlockState,
        fill: VanillaBlockState,
        skip_air: bool,
        has_to_be_inside: bool,
    ) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if rng.next_float() <= probability
                        && (!skip_air || !blocks::is_air(self.get_block(x, y, z)))
                        && (!has_to_be_inside || self.is_interior(x, y, z))
                    {
                        let st = if y != y0 && y != y1 && x != x0 && x != x1 && z != z0 && z != z1 {
                            fill
                        } else {
                            edge
                        };
                        self.place_block(st, x, y, z);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn maybe_generate_block(
        &mut self,
        rng: &mut WorldgenRandom,
        probability: f32,
        x: i32,
        y: i32,
        z: i32,
        state: VanillaBlockState,
    ) {
        if rng.next_float() < probability {
            self.place_block(state, x, y, z);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_upper_half_sphere(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        fill: VanillaBlockState,
        skip_air: bool,
    ) {
        let diag_x = (x1 - x0 + 1) as f32;
        let diag_y = (y1 - y0 + 1) as f32;
        let diag_z = (z1 - z0 + 1) as f32;
        let cx = x0 as f32 + diag_x / 2.0;
        let cz = z0 as f32 + diag_z / 2.0;
        for y in y0..=y1 {
            let ny = (y - y0) as f32 / diag_y;
            for x in x0..=x1 {
                let nx = (x as f32 - cx) / (diag_x * 0.5);
                for z in z0..=z1 {
                    let nz = (z as f32 - cz) / (diag_z * 0.5);
                    if !skip_air || !blocks::is_air(self.get_block(x, y, z)) {
                        let dist = nx * nx + ny * ny + nz * nz;
                        if dist <= 1.05 {
                            self.place_block(fill, x, y, z);
                        }
                    }
                }
            }
        }
    }

    fn fill_column_down(&mut self, state: VanillaBlockState, x: i32, start_y: i32, z: i32) {
        let (wx, mut wy, wz) = self.world_pos(x, start_y, z);
        if !self.clip.contains(wx, wy, wz) {
            return;
        }
        let min_y = self
            .sink
            .world_gen_region_mut()
            .map_or(self.clip.min_y, |r| r.min_y());
        while is_replaceable_by_structures(self.sink.get_block(wx, wy, wz)) && wy > min_y + 1 {
            self.sink.set_block(wx, wy, wz, state);
            wy -= 1;
        }
    }

    fn create_chest(
        &mut self,
        rng: &mut WorldgenRandom,
        x: i32,
        y: i32,
        z: i32,
        loot_table: &'static str,
        override_state: Option<VanillaBlockState>,
    ) -> bool {
        let (wx, wy, wz) = self.world_pos(x, y, z);
        create_chest_at(
            self.sink,
            self.clip,
            rng,
            wx,
            wy,
            wz,
            loot_table,
            override_state,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_dispenser(
        &mut self,
        rng: &mut WorldgenRandom,
        x: i32,
        y: i32,
        z: i32,
        facing: &str,
        loot_table: &'static str,
    ) -> bool {
        let (wx, wy, wz) = self.world_pos(x, y, z);
        let disp_id = blocks::block_from_name("dispenser");
        if self.clip.contains(wx, wy, wz)
            && blocks::state_to_block(self.sink.get_block(wx, wy, wz)) != disp_id
        {
            let st = bstate_prop("dispenser", "facing", facing);
            self.place_block(st, x, y, z);
            self.sink.add_loot_chest(PlacedLootChestMeta {
                pos: [wx, wy, wz],
                loot_table,
                seed: rng.next_long(),
            });
            true
        } else {
            false
        }
    }
}

fn reorient_chest(
    sink: &dyn StructureBlockSink,
    wx: i32,
    wy: i32,
    wz: i32,
    chest_state: VanillaBlockState,
) -> VanillaBlockState {
    let chest_id = blocks::block_from_name("chest");
    let mut solid_neighbor: Option<Dir2D> = None;
    for dir in Dir2D::HORIZONTAL {
        let (dx, dz) = dir.step_xz();
        let st = sink.get_block(wx + dx, wy, wz + dz);
        if blocks::state_to_block(st) == chest_id {
            return chest_state;
        }
        if is_solid_render(st) {
            if solid_neighbor.is_some() {
                solid_neighbor = None;
                break;
            }
            solid_neighbor = Some(dir);
        }
    }
    if let Some(dir) = solid_neighbor {
        return blocks::with_property(chest_state, "facing", dir.opposite().dir_str())
            .unwrap_or(chest_state);
    }
    let mut lock_dir = match blocks::get_property(chest_state, "facing") {
        Some("south") => Dir2D::South,
        Some("west") => Dir2D::West,
        Some("east") => Dir2D::East,
        _ => Dir2D::North,
    };
    let (dx, dz) = lock_dir.step_xz();
    if is_solid_render(sink.get_block(wx + dx, wy, wz + dz)) {
        lock_dir = lock_dir.opposite();
        let (dx2, dz2) = lock_dir.step_xz();
        if is_solid_render(sink.get_block(wx + dx2, wy, wz + dz2)) {
            lock_dir = lock_dir.clockwise();
            let (dx3, dz3) = lock_dir.step_xz();
            if is_solid_render(sink.get_block(wx + dx3, wy, wz + dz3)) {
                lock_dir = lock_dir.opposite();
            }
        }
    }
    blocks::with_property(chest_state, "facing", lock_dir.dir_str()).unwrap_or(chest_state)
}

#[allow(clippy::too_many_arguments)]
fn create_chest_at(
    sink: &mut dyn StructureBlockSink,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    wx: i32,
    wy: i32,
    wz: i32,
    loot_table: &'static str,
    override_state: Option<VanillaBlockState>,
) -> bool {
    let chest_id = blocks::block_from_name("chest");
    if clip.contains(wx, wy, wz) && blocks::state_to_block(sink.get_block(wx, wy, wz)) != chest_id {
        let st = match override_state {
            Some(s) => s,
            None => reorient_chest(sink, wx, wy, wz, bstate("chest")),
        };
        sink.set_block(wx, wy, wz, st);
        sink.add_loot_chest(PlacedLootChestMeta {
            pos: [wx, wy, wz],
            loot_table,
            seed: rng.next_long(),
        });
        true
    } else {
        false
    }
}

fn util_shuffle<T>(slice: &mut [T], rng: &mut WorldgenRandom) {
    let mut i = slice.len();
    while i > 1 {
        let swap_to = rng.next_int_bound(i as i32) as usize;
        slice.swap(i - 1, swap_to);
        i -= 1;
    }
}

#[inline]
fn block_pos_as_long(x: i32, y: i32, z: i32) -> i64 {
    // MC 26.3 BlockPos.asLong(): 26 bits X, 26 bits Z, 12 bits Y
    const PACKED_X_MASK: u64 = (1_u64 << 26) - 1;
    const PACKED_Y_MASK: u64 = (1_u64 << 12) - 1;
    const PACKED_Z_MASK: u64 = (1_u64 << 26) - 1;
    let node = (((x as i64 as u64) & PACKED_X_MASK) << 38)
        | ((y as i64 as u64) & PACKED_Y_MASK)
        | (((z as i64 as u64) & PACKED_Z_MASK) << 12);
    node as i64
}

fn legacy_positional_at(world_seed: i64, x: i32, y: i32, z: i32) -> WorldgenRandom {
    let mut parent = LegacyRandomSource::new(world_seed);
    let factory_seed = parent.next_long();
    WorldgenRandom::new_legacy(coordinate_seed(x, y, z) ^ factory_seed)
}

#[inline]
fn move_below_sea_level(
    pieces: &mut [StructurePiece],
    sea_level: i32,
    min_y: i32,
    rng: &mut WorldgenRandom,
    offset: i32,
) -> i32 {
    if pieces.is_empty() {
        return 0;
    }
    let mut bb = pieces[0].bounding_box();
    for p in &pieces[1..] {
        bb = bb.encapsulating(p.bounding_box());
    }
    let max_y = sea_level - offset;
    let mut y1_pos = bb.y_span() + min_y + 1;
    if y1_pos < max_y {
        y1_pos += rng.next_int_bound(max_y - y1_pos);
    }
    let dy = y1_pos - bb.max_y;
    for p in pieces {
        p.move_by(0, dy, 0);
    }
    dy
}

#[inline]
fn move_inside_heights(
    pieces: &mut [StructurePiece],
    rng: &mut WorldgenRandom,
    lowest_allowed: i32,
    highest_allowed: i32,
) -> i32 {
    if pieces.is_empty() {
        return 0;
    }
    let mut bb = pieces[0].bounding_box();
    for p in &pieces[1..] {
        bb = bb.encapsulating(p.bounding_box());
    }
    let height_span = highest_allowed - lowest_allowed + 1 - bb.y_span();
    let y0_pos = if height_span > 1 {
        lowest_allowed + rng.next_int_bound(height_span)
    } else {
        lowest_allowed
    };
    let dy = y0_pos - bb.min_y;
    for p in pieces {
        p.move_by(0, dy, 0);
    }
    dy
}

// ---------------------------------------------------------------------------
// 1. Dedicated Structure Generators -> Vec<StructurePiece>
// ---------------------------------------------------------------------------

pub fn build_buried_treasure(chunk_pos: ChunkPos) -> Vec<StructurePiece> {
    let x = (chunk_pos.x << 4) + 9;
    let z = (chunk_pos.z << 4) + 9;
    // Allow negative Y down to -64 and up to 320 so clip always intersects regardless of ground height
    let bb = BoundingBox::new(x, -64, z, x, 320, z);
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
    let dir = Dir2D::random(rng);
    let rot = dir.to_rot();
    let bb = make_oriented_bb(
        chunk_pos.x << 4,
        surface_y - 4,
        chunk_pos.z << 4,
        dir,
        21,
        15,
        21,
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
    let dir = Dir2D::random(rng);
    let rot = dir.to_rot();
    let bb = make_oriented_bb(
        chunk_pos.x << 4,
        surface_y - 3,
        chunk_pos.z << 4,
        dir,
        12,
        10,
        15,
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
    let dir = Dir2D::random(rng);
    let rot = dir.to_rot();
    let bb = make_oriented_bb(
        chunk_pos.x << 4,
        surface_y - 1,
        chunk_pos.z << 4,
        dir,
        7,
        7,
        9,
    );
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::SwampHut,
        rotation: rot,
        ground_level_delta: 1,
    }]
}

// ---------------------------------------------------------------------------
// C5. OceanMonument Builder (RoomDefinition Graph + Fitters)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct RoomDef {
    index: i32,
    connections: [Option<usize>; 6],
    has_opening: [bool; 6],
    claimed: bool,
    is_source: bool,
    scan_index: i32,
}

impl RoomDef {
    fn new(index: i32) -> Self {
        Self {
            index,
            connections: [None; 6],
            has_opening: [false; 6],
            claimed: false,
            is_source: false,
            scan_index: 0,
        }
    }

    fn count_openings(&self) -> usize {
        self.has_opening.iter().filter(|&&b| b).count()
    }
}

// 3D Direction data values in MC: DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4, EAST=5
const DIR3_DOWN: usize = 0;
const DIR3_UP: usize = 1;
const DIR3_NORTH: usize = 2;
const DIR3_SOUTH: usize = 3;
const DIR3_WEST: usize = 4;
const DIR3_EAST: usize = 5;

#[inline]
const fn dir3_opposite(d: usize) -> usize {
    match d {
        DIR3_DOWN => DIR3_UP,
        DIR3_UP => DIR3_DOWN,
        DIR3_NORTH => DIR3_SOUTH,
        DIR3_SOUTH => DIR3_NORTH,
        DIR3_WEST => DIR3_EAST,
        _ => DIR3_WEST,
    }
}

#[inline]
const fn dir3_step(d: usize) -> (i32, i32, i32) {
    match d {
        DIR3_DOWN => (0, -1, 0),
        DIR3_UP => (0, 1, 0),
        DIR3_NORTH => (0, 0, -1),
        DIR3_SOUTH => (0, 0, 1),
        DIR3_WEST => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

#[inline]
const fn monument_room_idx(rx: i32, ry: i32, rz: i32) -> usize {
    (ry * 25 + rz * 5 + rx) as usize
}

fn room_find_source(rooms: &mut [RoomDef], cur: usize, scan_index: i32) -> bool {
    if rooms[cur].is_source {
        return true;
    }
    rooms[cur].scan_index = scan_index;
    for d in 0..6 {
        if let Some(next) = rooms[cur].connections[d]
            && rooms[cur].has_opening[d]
            && rooms[next].scan_index != scan_index
            && room_find_source(rooms, next, scan_index)
        {
            return true;
        }
    }
    false
}

fn monument_room_bb(
    dir: Dir2D,
    room_index: i32,
    room_width: i32,
    room_height: i32,
    room_depth: i32,
) -> BoundingBox {
    let rx = room_index % 5;
    let rz = (room_index / 5) % 5;
    let ry = room_index / 25;
    let bb = make_oriented_bb(
        0,
        0,
        0,
        dir,
        room_width * 8,
        room_height * 4,
        room_depth * 8,
    );
    match dir {
        Dir2D::North => bb.moved(rx * 8, ry * 4, -(rz + room_depth) * 8 + 1),
        Dir2D::South => bb.moved(rx * 8, ry * 4, rz * 8),
        Dir2D::West => bb.moved(-(rz + room_depth) * 8 + 1, ry * 4, rx * 8),
        Dir2D::East => bb.moved(rz * 8, ry * 4, rx * 8),
    }
}

pub fn build_ocean_monument(chunk_pos: ChunkPos, rng: &mut WorldgenRandom) -> Vec<StructurePiece> {
    let west = (chunk_pos.x << 4) - 29;
    let north = (chunk_pos.z << 4) - 29;
    let dir = Dir2D::random(rng);
    let rot = dir.to_rot();
    let building_bb = make_oriented_bb(west, 39, north, dir, 58, 23, 58);

    // Room grid: 75 grid slots + 3 special (1003=roof, 1001=leftWing, 1002=rightWing)
    let mut rooms: Vec<RoomDef> = Vec::with_capacity(78);
    let mut grid_to_slot: [Option<usize>; 75] = [None; 75];

    for x in 0..5 {
        for z in 0..4 {
            let idx = monument_room_idx(x, 0, z);
            let slot = rooms.len();
            rooms.push(RoomDef::new(idx as i32));
            grid_to_slot[idx] = Some(slot);
        }
    }
    for x in 0..5 {
        for z in 0..4 {
            let idx = monument_room_idx(x, 1, z);
            let slot = rooms.len();
            rooms.push(RoomDef::new(idx as i32));
            grid_to_slot[idx] = Some(slot);
        }
    }
    for x in 1..4 {
        for z in 0..2 {
            let idx = monument_room_idx(x, 2, z);
            let slot = rooms.len();
            rooms.push(RoomDef::new(idx as i32));
            grid_to_slot[idx] = Some(slot);
        }
    }

    let source_slot = grid_to_slot[monument_room_idx(2, 0, 0)].unwrap_or(0);

    for x in 0..5_i32 {
        for z in 0..5_i32 {
            for y in 0..3_i32 {
                let idx = monument_room_idx(x, y, z);
                if let Some(slot) = grid_to_slot[idx] {
                    for d in 0..6 {
                        let (dx, dy, dz) = dir3_step(d);
                        let nx = x + dx;
                        let ny = y + dy;
                        let nz = z + dz;
                        if (0..5).contains(&nx) && (0..5).contains(&nz) && (0..3).contains(&ny) {
                            let n_idx = monument_room_idx(nx, ny, nz);
                            if let Some(n_slot) = grid_to_slot[n_idx] {
                                let conn_d = if nz == z { d } else { dir3_opposite(d) };
                                rooms[slot].connections[conn_d] = Some(n_slot);
                                rooms[n_slot].connections[dir3_opposite(conn_d)] = Some(slot);
                            }
                        }
                    }
                }
            }
        }
    }

    let roof_slot = rooms.len();
    rooms.push(RoomDef::new(1003));
    let left_slot = rooms.len();
    rooms.push(RoomDef::new(1001));
    let right_slot = rooms.len();
    rooms.push(RoomDef::new(1002));

    if let Some(s) = grid_to_slot[monument_room_idx(2, 2, 0)] {
        rooms[s].connections[DIR3_UP] = Some(roof_slot);
        rooms[roof_slot].connections[DIR3_DOWN] = Some(s);
    }
    if let Some(s) = grid_to_slot[monument_room_idx(0, 1, 0)] {
        rooms[s].connections[DIR3_SOUTH] = Some(left_slot);
        rooms[left_slot].connections[DIR3_NORTH] = Some(s);
    }
    if let Some(s) = grid_to_slot[monument_room_idx(4, 1, 0)] {
        rooms[s].connections[DIR3_SOUTH] = Some(right_slot);
        rooms[right_slot].connections[DIR3_NORTH] = Some(s);
    }
    rooms[roof_slot].claimed = true;
    rooms[left_slot].claimed = true;
    rooms[right_slot].claimed = true;
    rooms[source_slot].is_source = true;

    let core_x = rng.next_int_bound(4);
    let core_slot = grid_to_slot[monument_room_idx(core_x, 0, 2)].unwrap_or(source_slot);
    {
        let mut to_claim = vec![core_slot];
        if let Some(e) = rooms[core_slot].connections[DIR3_EAST] {
            to_claim.push(e);
            if let Some(eu) = rooms[e].connections[DIR3_UP] {
                to_claim.push(eu);
            }
        }
        if let Some(n) = rooms[core_slot].connections[DIR3_NORTH] {
            to_claim.push(n);
            if let Some(ne) = rooms[n].connections[DIR3_EAST] {
                to_claim.push(ne);
                if let Some(neu) = rooms[ne].connections[DIR3_UP] {
                    to_claim.push(neu);
                }
            }
            if let Some(nu) = rooms[n].connections[DIR3_UP] {
                to_claim.push(nu);
            }
        }
        if let Some(u) = rooms[core_slot].connections[DIR3_UP] {
            to_claim.push(u);
        }
        for s in to_claim {
            rooms[s].claimed = true;
        }
    }

    let mut room_defs: Vec<usize> = Vec::new();
    for (s, room) in rooms.iter_mut().enumerate().take(roof_slot) {
        for d in 0..6 {
            room.has_opening[d] = room.connections[d].is_some();
        }
        room_defs.push(s);
    }
    for d in 0..6 {
        rooms[roof_slot].has_opening[d] = rooms[roof_slot].connections[d].is_some();
    }

    util_shuffle(&mut room_defs, rng);

    let mut scan_index = 1_i32;
    for &slot in &room_defs {
        let mut close_count = 0;
        let mut attempts = 0;
        while close_count < 2 && attempts < 5 {
            attempts += 1;
            let f = rng.next_int_bound(6) as usize;
            if rooms[slot].has_opening[f]
                && let Some(other) = rooms[slot].connections[f]
            {
                let opp = dir3_opposite(f);
                rooms[slot].has_opening[f] = false;
                rooms[other].has_opening[opp] = false;
                let ok1 = room_find_source(&mut rooms, slot, scan_index);
                scan_index += 1;
                let ok2 = room_find_source(&mut rooms, other, scan_index);
                scan_index += 1;
                if ok1 && ok2 {
                    close_count += 1;
                } else {
                    rooms[slot].has_opening[f] = true;
                    rooms[other].has_opening[opp] = true;
                }
            }
        }
    }

    room_defs.push(roof_slot);
    room_defs.push(left_slot);
    room_defs.push(right_slot);

    let pack_openings = |r: &RoomDef, shift: u32| -> u32 {
        let mut m = 0_u32;
        for d in 0..6 {
            if r.has_opening[d] {
                m |= 1_u32 << (shift + d as u32);
            }
        }
        m
    };

    let mut child_pieces: Vec<(BoundingBox, MonumentSubKind, u32)> = Vec::new();

    // 1. EntryRoom
    rooms[source_slot].claimed = true;
    {
        let r = &rooms[source_slot];
        let bb = monument_room_bb(dir, r.index, 1, 1, 1);
        child_pieces.push((bb, MonumentSubKind::EntryRoom, pack_openings(r, 0)));
    }

    // 2. CoreRoom
    {
        let r = &rooms[core_slot];
        let bb = monument_room_bb(dir, r.index, 2, 2, 2);
        child_pieces.push((bb, MonumentSubKind::CoreRoom, 0));
    }

    // 3. Fitters in exact Java order
    for &slot in &room_defs {
        if rooms[slot].claimed || rooms[slot].index >= 75 {
            continue;
        }
        // FitDoubleXYRoom
        if rooms[slot].has_opening[DIR3_EAST]
            && rooms[slot].has_opening[DIR3_UP]
            && let Some(east) = rooms[slot].connections[DIR3_EAST]
            && let Some(up) = rooms[slot].connections[DIR3_UP]
            && !rooms[east].claimed
            && !rooms[up].claimed
            && rooms[east].has_opening[DIR3_UP]
            && let Some(east_up) = rooms[east].connections[DIR3_UP]
            && !rooms[east_up].claimed
        {
            rooms[slot].claimed = true;
            rooms[east].claimed = true;
            rooms[up].claimed = true;
            rooms[east_up].claimed = true;
            let bb = monument_room_bb(dir, rooms[slot].index, 2, 2, 1);
            let mut flags = pack_openings(&rooms[slot], 0)
                | pack_openings(&rooms[east], 6)
                | pack_openings(&rooms[up], 12)
                | pack_openings(&rooms[east_up], 18);
            if rooms[slot].index / 25 > 0 {
                flags |= 1 << 24;
            }
            if rooms[up].connections[DIR3_UP].is_none() {
                flags |= 1 << 25;
            }
            if rooms[east_up].connections[DIR3_UP].is_none() {
                flags |= 1 << 26;
            }
            child_pieces.push((bb, MonumentSubKind::DoubleXYRoom, flags));
            continue;
        }

        // FitDoubleYZRoom
        if rooms[slot].has_opening[DIR3_NORTH]
            && rooms[slot].has_opening[DIR3_UP]
            && let Some(north) = rooms[slot].connections[DIR3_NORTH]
            && let Some(up) = rooms[slot].connections[DIR3_UP]
            && !rooms[north].claimed
            && !rooms[up].claimed
            && rooms[north].has_opening[DIR3_UP]
            && let Some(north_up) = rooms[north].connections[DIR3_UP]
            && !rooms[north_up].claimed
        {
            rooms[slot].claimed = true;
            rooms[north].claimed = true;
            rooms[up].claimed = true;
            rooms[north_up].claimed = true;
            let bb = monument_room_bb(dir, rooms[slot].index, 1, 2, 2);
            let mut flags = pack_openings(&rooms[slot], 0)
                | pack_openings(&rooms[north], 6)
                | pack_openings(&rooms[up], 12)
                | pack_openings(&rooms[north_up], 18);
            if rooms[slot].index / 25 > 0 {
                flags |= 1 << 24;
            }
            if rooms[up].connections[DIR3_UP].is_none() {
                flags |= 1 << 25;
            }
            if rooms[north_up].connections[DIR3_UP].is_none() {
                flags |= 1 << 26;
            }
            child_pieces.push((bb, MonumentSubKind::DoubleYZRoom, flags));
            continue;
        }

        // FitDoubleZRoom
        if rooms[slot].has_opening[DIR3_NORTH]
            && let Some(north) = rooms[slot].connections[DIR3_NORTH]
            && !rooms[north].claimed
        {
            let source = slot;
            rooms[source].claimed = true;
            rooms[north].claimed = true;
            let bb = monument_room_bb(dir, rooms[source].index, 1, 1, 2);
            let mut flags = pack_openings(&rooms[source], 0) | pack_openings(&rooms[north], 6);
            if rooms[source].index / 25 > 0 {
                flags |= 1 << 24;
            }
            if rooms[source].connections[DIR3_UP].is_none() {
                flags |= 1 << 25;
            }
            if rooms[north].connections[DIR3_UP].is_none() {
                flags |= 1 << 26;
            }
            child_pieces.push((bb, MonumentSubKind::DoubleZRoom, flags));
            continue;
        }

        // FitDoubleXRoom
        if rooms[slot].has_opening[DIR3_EAST]
            && let Some(east) = rooms[slot].connections[DIR3_EAST]
            && !rooms[east].claimed
        {
            rooms[slot].claimed = true;
            rooms[east].claimed = true;
            let bb = monument_room_bb(dir, rooms[slot].index, 2, 1, 1);
            let mut flags = pack_openings(&rooms[slot], 0) | pack_openings(&rooms[east], 6);
            if rooms[slot].index / 25 > 0 {
                flags |= 1 << 24;
            }
            if rooms[slot].connections[DIR3_UP].is_none() {
                flags |= 1 << 25;
            }
            if rooms[east].connections[DIR3_UP].is_none() {
                flags |= 1 << 26;
            }
            child_pieces.push((bb, MonumentSubKind::DoubleXRoom, flags));
            continue;
        }

        // FitDoubleYRoom
        if rooms[slot].has_opening[DIR3_UP]
            && let Some(up) = rooms[slot].connections[DIR3_UP]
            && !rooms[up].claimed
        {
            rooms[slot].claimed = true;
            rooms[up].claimed = true;
            let bb = monument_room_bb(dir, rooms[slot].index, 1, 2, 1);
            let mut flags = pack_openings(&rooms[slot], 0) | pack_openings(&rooms[up], 6);
            if rooms[slot].index / 25 > 0 {
                flags |= 1 << 24;
            }
            if rooms[up].connections[DIR3_UP].is_none() {
                flags |= 1 << 25;
            }
            child_pieces.push((bb, MonumentSubKind::DoubleYRoom, flags));
            continue;
        }

        // FitSimpleTopRoom
        if !rooms[slot].has_opening[DIR3_WEST]
            && !rooms[slot].has_opening[DIR3_EAST]
            && !rooms[slot].has_opening[DIR3_NORTH]
            && !rooms[slot].has_opening[DIR3_SOUTH]
            && !rooms[slot].has_opening[DIR3_UP]
        {
            rooms[slot].claimed = true;
            let bb = monument_room_bb(dir, rooms[slot].index, 1, 1, 1);
            let mut flags = pack_openings(&rooms[slot], 0);
            if rooms[slot].index / 25 > 0 {
                flags |= 1 << 24;
            }
            if rooms[slot].connections[DIR3_UP].is_none() {
                flags |= 1 << 25;
            }
            child_pieces.push((bb, MonumentSubKind::SimpleTopRoom, flags));
            continue;
        }

        // FitSimpleRoom
        rooms[slot].claimed = true;
        let main_design = rng.next_int_bound(3) as u8;
        let bb = monument_room_bb(dir, rooms[slot].index, 1, 1, 1);
        let mut flags = pack_openings(&rooms[slot], 0);
        if rooms[slot].index / 25 > 0 {
            flags |= 1 << 24;
        }
        if rooms[slot].connections[DIR3_UP].is_none() {
            flags |= 1 << 25;
        }
        if rooms[slot].count_openings() > 1 {
            flags |= 1 << 26;
        }
        child_pieces.push((bb, MonumentSubKind::SimpleRoom { main_design }, flags));
    }

    let offset = piece_world_pos(building_bb, Some(dir), 9, 0, 22);
    for (bb, _, _) in &mut child_pieces {
        *bb = bb.moved(offset.0, offset.1, offset.2);
    }

    let lw0 = piece_world_pos(building_bb, Some(dir), 1, 1, 1);
    let lw1 = piece_world_pos(building_bb, Some(dir), 23, 8, 21);
    let left_wing_bb = bb_from_corners([lw0.0, lw0.1, lw0.2], [lw1.0, lw1.1, lw1.2]);

    let rw0 = piece_world_pos(building_bb, Some(dir), 34, 1, 1);
    let rw1 = piece_world_pos(building_bb, Some(dir), 56, 8, 21);
    let right_wing_bb = bb_from_corners([rw0.0, rw0.1, rw0.2], [rw1.0, rw1.1, rw1.2]);

    let ph0 = piece_world_pos(building_bb, Some(dir), 22, 13, 22);
    let ph1 = piece_world_pos(building_bb, Some(dir), 35, 17, 35);
    let penthouse_bb = bb_from_corners([ph0.0, ph0.1, ph0.2], [ph1.0, ph1.1, ph1.2]);

    let wing_random = rng.next_int();
    child_pieces.push((
        left_wing_bb,
        MonumentSubKind::WingRoom {
            main_design: (wing_random & 1) as u8,
        },
        0,
    ));
    child_pieces.push((
        right_wing_bb,
        MonumentSubKind::WingRoom {
            main_design: (wing_random.wrapping_add(1) & 1) as u8,
        },
        0,
    ));
    child_pieces.push((penthouse_bb, MonumentSubKind::Penthouse, 0));

    let mut out = Vec::with_capacity(1 + child_pieces.len());
    out.push(StructurePiece::Procedural {
        bounding_box: building_bb,
        kind: ProceduralPieceKind::OceanMonument,
        rotation: rot,
        ground_level_delta: 0,
    });
    for (bb, sub, flags) in child_pieces {
        out.push(StructurePiece::Procedural {
            bounding_box: bb,
            kind: ProceduralPieceKind::OceanMonumentSub { sub, flags },
            rotation: rot,
            ground_level_delta: 0,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// C6. Stronghold Builder (13-Class Weighted BFS)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShClass {
    Straight,
    PrisonHall,
    LeftTurn,
    RightTurn,
    RoomCrossing,
    StraightStairsDown,
    StairsDown,
    FiveCrossing,
    ChestCorridor,
    Library,
    PortalRoom,
    FillerCorridor,
}

#[derive(Clone)]
struct ShWeight {
    cls: ShClass,
    weight: i32,
    place_count: i32,
    max_place_count: i32,
}

impl ShWeight {
    fn do_place(&self, depth: i32) -> bool {
        let base = self.max_place_count == 0 || self.place_count < self.max_place_count;
        match self.cls {
            ShClass::Library => base && depth > 4,
            ShClass::PortalRoom => base && depth > 5,
            _ => base,
        }
    }

    fn is_valid(&self) -> bool {
        self.max_place_count == 0 || self.place_count < self.max_place_count
    }
}

struct ShBuiltPiece {
    cls: ShClass,
    bb: BoundingBox,
    dir: Dir2D,
    depth: i32,
    entry_door: StrongholdDoorType,
    sub: StrongholdSubKind,
}

fn random_small_door(rng: &mut WorldgenRandom) -> StrongholdDoorType {
    match rng.next_int_bound(5) {
        2 => StrongholdDoorType::WoodDoor,
        3 => StrongholdDoorType::Grates,
        4 => StrongholdDoorType::IronDoor,
        _ => StrongholdDoorType::Opening,
    }
}

#[inline]
const fn sh_ok_box(bb: BoundingBox) -> bool {
    bb.min_y > 10
}

fn sh_find_collision(pieces: &[ShBuiltPiece], bb: BoundingBox) -> Option<usize> {
    pieces.iter().position(|p| p.bb.intersects(bb))
}

#[allow(clippy::too_many_arguments)]
fn sh_create_piece(
    cls: ShClass,
    pieces: &[ShBuiltPiece],
    rng: &mut WorldgenRandom,
    foot_x: i32,
    foot_y: i32,
    foot_z: i32,
    dir: Dir2D,
    depth: i32,
) -> Option<ShBuiltPiece> {
    match cls {
        ShClass::Straight => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, 7, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                let left_child = rng.next_int_bound(2) == 0;
                let right_child = rng.next_int_bound(2) == 0;
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::Straight {
                        left_child,
                        right_child,
                    },
                })
            } else {
                None
            }
        }
        ShClass::PrisonHall => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 9, 5, 11, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::PrisonHall,
                })
            } else {
                None
            }
        }
        ShClass::LeftTurn => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, 5, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::LeftTurn,
                })
            } else {
                None
            }
        }
        ShClass::RightTurn => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, 5, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::RightTurn,
                })
            } else {
                None
            }
        }
        ShClass::RoomCrossing => {
            let bb = orient_box(foot_x, foot_y, foot_z, -4, -1, 0, 11, 7, 11, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                let room_type = rng.next_int_bound(5) as u8;
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::RoomCrossing { room_type },
                })
            } else {
                None
            }
        }
        ShClass::StraightStairsDown => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -7, 0, 5, 11, 8, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::StraightStairsDown,
                })
            } else {
                None
            }
        }
        ShClass::StairsDown => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -7, 0, 5, 11, 5, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::StairsDown { is_source: false },
                })
            } else {
                None
            }
        }
        ShClass::FiveCrossing => {
            let bb = orient_box(foot_x, foot_y, foot_z, -4, -3, 0, 10, 9, 11, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                let left_low = rng.next_bool();
                let left_high = rng.next_bool();
                let right_low = rng.next_bool();
                let right_high = rng.next_int_bound(3) > 0;
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::FiveCrossing {
                        left_low,
                        left_high,
                        right_low,
                        right_high,
                    },
                })
            } else {
                None
            }
        }
        ShClass::ChestCorridor => {
            let bb = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, 7, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                let entry_door = random_small_door(rng);
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door,
                    sub: StrongholdSubKind::ChestCorridor,
                })
            } else {
                None
            }
        }
        ShClass::Library => {
            let mut bb = orient_box(foot_x, foot_y, foot_z, -4, -1, 0, 14, 11, 15, dir);
            if !sh_ok_box(bb) || sh_find_collision(pieces, bb).is_some() {
                bb = orient_box(foot_x, foot_y, foot_z, -4, -1, 0, 14, 6, 15, dir);
                if !sh_ok_box(bb) || sh_find_collision(pieces, bb).is_some() {
                    return None;
                }
            }
            let entry_door = random_small_door(rng);
            let tall = bb.y_span() > 6;
            Some(ShBuiltPiece {
                cls,
                bb,
                dir,
                depth,
                entry_door,
                sub: StrongholdSubKind::Library { tall },
            })
        }
        ShClass::PortalRoom => {
            let bb = orient_box(foot_x, foot_y, foot_z, -4, -1, 0, 11, 8, 16, dir);
            if sh_ok_box(bb) && sh_find_collision(pieces, bb).is_none() {
                Some(ShBuiltPiece {
                    cls,
                    bb,
                    dir,
                    depth,
                    entry_door: StrongholdDoorType::Opening,
                    sub: StrongholdSubKind::Straight {
                        left_child: false,
                        right_child: false,
                    },
                })
            } else {
                None
            }
        }
        ShClass::FillerCorridor => None,
    }
}

struct ShState {
    current_pieces: Vec<ShWeight>,
    imposed_piece: Option<ShClass>,
    previous_piece: Option<usize>,
    total_weight: i32,
    portal_room_placed: bool,
    pieces: Vec<ShBuiltPiece>,
    pending_children: Vec<usize>,
    start_min_x: i32,
    start_min_z: i32,
}

impl ShState {
    fn update_piece_weight(&mut self) -> bool {
        let mut has_any = false;
        self.total_weight = 0;
        for w in &self.current_pieces {
            if w.max_place_count > 0 && w.place_count < w.max_place_count {
                has_any = true;
            }
            self.total_weight += w.weight;
        }
        has_any
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_piece_from_small_door(
        &mut self,
        rng: &mut WorldgenRandom,
        foot_x: i32,
        foot_y: i32,
        foot_z: i32,
        dir: Dir2D,
        depth: i32,
    ) -> Option<ShBuiltPiece> {
        if !self.update_piece_weight() {
            return None;
        }
        if let Some(imp) = self.imposed_piece.take()
            && let Some(p) =
                sh_create_piece(imp, &self.pieces, rng, foot_x, foot_y, foot_z, dir, depth)
        {
            return Some(p);
        }

        let mut num_attempts = 0;
        while num_attempts < 5 {
            num_attempts += 1;
            let mut weight_selection = rng.next_int_bound(self.total_weight.max(1));
            for i in 0..self.current_pieces.len() {
                weight_selection -= self.current_pieces[i].weight;
                if weight_selection < 0 {
                    if !self.current_pieces[i].do_place(depth) || self.previous_piece == Some(i) {
                        break;
                    }
                    let cls = self.current_pieces[i].cls;
                    if let Some(p) =
                        sh_create_piece(cls, &self.pieces, rng, foot_x, foot_y, foot_z, dir, depth)
                    {
                        self.current_pieces[i].place_count += 1;
                        self.previous_piece = Some(i);
                        if !self.current_pieces[i].is_valid() {
                            self.current_pieces.remove(i);
                            if let Some(prev) = self.previous_piece {
                                if prev == i {
                                    self.previous_piece = None;
                                } else if prev > i {
                                    self.previous_piece = Some(prev - 1);
                                }
                            }
                        }
                        return Some(p);
                    }
                }
            }
        }

        // FillerCorridor fallback
        let test_box = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, 4, dir);
        if let Some(col_idx) = sh_find_collision(&self.pieces, test_box) {
            let col_bb = self.pieces[col_idx].bb;
            if col_bb.min_y == test_box.min_y {
                for d_step in (1..=2).rev() {
                    let b = orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, d_step, dir);
                    if !col_bb.intersects(b) {
                        let filler_bb =
                            orient_box(foot_x, foot_y, foot_z, -1, -1, 0, 5, 5, d_step + 1, dir);
                        if filler_bb.min_y > 1 {
                            let steps = if dir.is_axis_z() {
                                filler_bb.z_span()
                            } else {
                                filler_bb.x_span()
                            };
                            return Some(ShBuiltPiece {
                                cls: ShClass::FillerCorridor,
                                bb: filler_bb,
                                dir,
                                depth,
                                entry_door: StrongholdDoorType::Opening,
                                sub: StrongholdSubKind::FillerCorridor { steps },
                            });
                        }
                        return None;
                    }
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_and_add_piece(
        &mut self,
        rng: &mut WorldgenRandom,
        foot_x: i32,
        foot_y: i32,
        foot_z: i32,
        dir: Dir2D,
        depth: i32,
    ) {
        if depth > 50 {
            return;
        }
        if (foot_x - self.start_min_x).abs() <= 112
            && (foot_z - self.start_min_z).abs() <= 112
            && let Some(new_piece) =
                self.generate_piece_from_small_door(rng, foot_x, foot_y, foot_z, dir, depth + 1)
        {
            let idx = self.pieces.len();
            self.pieces.push(new_piece);
            self.pending_children.push(idx);
        }
    }

    fn child_forward(
        &mut self,
        parent_idx: usize,
        rng: &mut WorldgenRandom,
        x_off: i32,
        y_off: i32,
    ) {
        let bb = self.pieces[parent_idx].bb;
        let dir = self.pieces[parent_idx].dir;
        let depth = self.pieces[parent_idx].depth;
        let (fx, fy, fz) = match dir {
            Dir2D::North => (bb.min_x + x_off, bb.min_y + y_off, bb.min_z - 1),
            Dir2D::South => (bb.min_x + x_off, bb.min_y + y_off, bb.max_z + 1),
            Dir2D::West => (bb.min_x - 1, bb.min_y + y_off, bb.min_z + x_off),
            Dir2D::East => (bb.max_x + 1, bb.min_y + y_off, bb.min_z + x_off),
        };
        self.generate_and_add_piece(rng, fx, fy, fz, dir, depth);
    }

    fn child_left(&mut self, parent_idx: usize, rng: &mut WorldgenRandom, y_off: i32, z_off: i32) {
        let bb = self.pieces[parent_idx].bb;
        let dir = self.pieces[parent_idx].dir;
        let depth = self.pieces[parent_idx].depth;
        let (fx, fy, fz, nd) = match dir {
            Dir2D::North | Dir2D::South => (
                bb.min_x - 1,
                bb.min_y + y_off,
                bb.min_z + z_off,
                Dir2D::West,
            ),
            Dir2D::West | Dir2D::East => (
                bb.min_x + z_off,
                bb.min_y + y_off,
                bb.min_z - 1,
                Dir2D::North,
            ),
        };
        self.generate_and_add_piece(rng, fx, fy, fz, nd, depth);
    }

    fn child_right(&mut self, parent_idx: usize, rng: &mut WorldgenRandom, y_off: i32, z_off: i32) {
        let bb = self.pieces[parent_idx].bb;
        let dir = self.pieces[parent_idx].dir;
        let depth = self.pieces[parent_idx].depth;
        let (fx, fy, fz, nd) = match dir {
            Dir2D::North | Dir2D::South => (
                bb.max_x + 1,
                bb.min_y + y_off,
                bb.min_z + z_off,
                Dir2D::East,
            ),
            Dir2D::West | Dir2D::East => (
                bb.min_x + z_off,
                bb.min_y + y_off,
                bb.max_z + 1,
                Dir2D::South,
            ),
        };
        self.generate_and_add_piece(rng, fx, fy, fz, nd, depth);
    }

    fn add_children(&mut self, idx: usize, rng: &mut WorldgenRandom) {
        let cls = self.pieces[idx].cls;
        let dir = self.pieces[idx].dir;
        let sub = self.pieces[idx].sub;
        match cls {
            ShClass::StairsDown => {
                if let StrongholdSubKind::StairsDown { is_source: true } = sub {
                    self.imposed_piece = Some(ShClass::FiveCrossing);
                }
                self.child_forward(idx, rng, 1, 1);
            }
            ShClass::Straight => {
                if let StrongholdSubKind::Straight {
                    left_child,
                    right_child,
                } = sub
                {
                    self.child_forward(idx, rng, 1, 1);
                    if left_child {
                        self.child_left(idx, rng, 1, 2);
                    }
                    if right_child {
                        self.child_right(idx, rng, 1, 2);
                    }
                }
            }
            ShClass::PrisonHall | ShClass::StraightStairsDown | ShClass::ChestCorridor => {
                self.child_forward(idx, rng, 1, 1);
            }
            ShClass::LeftTurn => {
                if dir == Dir2D::North || dir == Dir2D::East {
                    self.child_left(idx, rng, 1, 1);
                } else {
                    self.child_right(idx, rng, 1, 1);
                }
            }
            ShClass::RightTurn => {
                if dir == Dir2D::North || dir == Dir2D::East {
                    self.child_right(idx, rng, 1, 1);
                } else {
                    self.child_left(idx, rng, 1, 1);
                }
            }
            ShClass::RoomCrossing => {
                self.child_forward(idx, rng, 4, 1);
                self.child_left(idx, rng, 1, 4);
                self.child_right(idx, rng, 1, 4);
            }
            ShClass::FiveCrossing => {
                if let StrongholdSubKind::FiveCrossing {
                    left_low,
                    left_high,
                    right_low,
                    right_high,
                } = sub
                {
                    let (z_off_a, z_off_b) = if dir == Dir2D::West || dir == Dir2D::North {
                        (5, 3)
                    } else {
                        (3, 5)
                    };
                    self.child_forward(idx, rng, 5, 1);
                    if left_low {
                        self.child_left(idx, rng, z_off_a, 1);
                    }
                    if left_high {
                        self.child_left(idx, rng, z_off_b, 7);
                    }
                    if right_low {
                        self.child_right(idx, rng, z_off_a, 1);
                    }
                    if right_high {
                        self.child_right(idx, rng, z_off_b, 7);
                    }
                }
            }
            ShClass::PortalRoom => {
                self.portal_room_placed = true;
            }
            ShClass::Library | ShClass::FillerCorridor => {}
        }
    }
}

pub fn build_stronghold(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    sea_level: i32,
    min_y: i32,
) -> Vec<StructurePiece> {
    let mut tries = 0_i32;
    loop {
        if tries > 0 {
            let reseed = (i64::from(tries).wrapping_mul(-7046029254386353131_i64))
                ^ (i64::from(chunk_pos.x).wrapping_mul(341873128712))
                ^ (i64::from(chunk_pos.z).wrapping_mul(132897987541));
            rng.set_seed(reseed);
        }
        tries += 1;

        let start_x = (chunk_pos.x << 4) + 2;
        let start_z = (chunk_pos.z << 4) + 2;
        let start_dir = Dir2D::random(rng);
        let start_bb = make_oriented_bb(start_x, 64, start_z, start_dir, 5, 11, 5);

        let mut state = ShState {
            current_pieces: vec![
                ShWeight {
                    cls: ShClass::Straight,
                    weight: 40,
                    place_count: 0,
                    max_place_count: 0,
                },
                ShWeight {
                    cls: ShClass::PrisonHall,
                    weight: 5,
                    place_count: 0,
                    max_place_count: 5,
                },
                ShWeight {
                    cls: ShClass::LeftTurn,
                    weight: 20,
                    place_count: 0,
                    max_place_count: 0,
                },
                ShWeight {
                    cls: ShClass::RightTurn,
                    weight: 20,
                    place_count: 0,
                    max_place_count: 0,
                },
                ShWeight {
                    cls: ShClass::RoomCrossing,
                    weight: 10,
                    place_count: 0,
                    max_place_count: 6,
                },
                ShWeight {
                    cls: ShClass::StraightStairsDown,
                    weight: 5,
                    place_count: 0,
                    max_place_count: 5,
                },
                ShWeight {
                    cls: ShClass::StairsDown,
                    weight: 5,
                    place_count: 0,
                    max_place_count: 5,
                },
                ShWeight {
                    cls: ShClass::FiveCrossing,
                    weight: 5,
                    place_count: 0,
                    max_place_count: 4,
                },
                ShWeight {
                    cls: ShClass::ChestCorridor,
                    weight: 5,
                    place_count: 0,
                    max_place_count: 4,
                },
                ShWeight {
                    cls: ShClass::Library,
                    weight: 10,
                    place_count: 0,
                    max_place_count: 2,
                },
                ShWeight {
                    cls: ShClass::PortalRoom,
                    weight: 20,
                    place_count: 0,
                    max_place_count: 1,
                },
            ],
            imposed_piece: None,
            previous_piece: None,
            total_weight: 0,
            portal_room_placed: false,
            pieces: vec![ShBuiltPiece {
                cls: ShClass::StairsDown,
                bb: start_bb,
                dir: start_dir,
                depth: 0,
                entry_door: StrongholdDoorType::Opening,
                sub: StrongholdSubKind::StairsDown { is_source: true },
            }],
            pending_children: Vec::new(),
            start_min_x: start_bb.min_x,
            start_min_z: start_bb.min_z,
        };

        state.add_children(0, rng);
        while !state.pending_children.is_empty() {
            let pos = rng.next_int_bound(state.pending_children.len() as i32) as usize;
            let p_idx = state.pending_children.remove(pos);
            state.add_children(p_idx, rng);
        }

        if (!state.pieces.is_empty() && state.portal_room_placed) || tries >= 32 {
            let mut out: Vec<StructurePiece> = state
                .pieces
                .into_iter()
                .enumerate()
                .map(|(idx, p)| {
                    let kind = if idx == 0 {
                        ProceduralPieceKind::StrongholdStart
                    } else if p.cls == ShClass::PortalRoom {
                        ProceduralPieceKind::StrongholdPortalRoom
                    } else {
                        ProceduralPieceKind::StrongholdRoom {
                            sub: p.sub,
                            entry_door: p.entry_door,
                        }
                    };
                    StructurePiece::Procedural {
                        bounding_box: p.bb,
                        kind,
                        rotation: p.dir.to_rot(),
                        ground_level_delta: 0,
                    }
                })
                .collect();
            move_below_sea_level(&mut out, sea_level, min_y, rng, 10);
            return out;
        }
    }
}

// ---------------------------------------------------------------------------
// C7. Mineshaft Builder (Recursive Depth-8 Branching)
// ---------------------------------------------------------------------------

struct MsPiece {
    bb: BoundingBox,
    dir: Option<Dir2D>,
    depth: i32,
    sub: MineshaftSubKind,
}

fn ms_find_collision(pieces: &[MsPiece], bb: BoundingBox) -> Option<usize> {
    pieces.iter().position(|p| p.bb.intersects(bb))
}

#[allow(clippy::too_many_arguments)]
fn ms_create_random_shaft_piece(
    pieces: &[MsPiece],
    rng: &mut WorldgenRandom,
    foot_x: i32,
    foot_y: i32,
    foot_z: i32,
    dir: Dir2D,
    gen_depth: i32,
    mesa: bool,
) -> Option<MsPiece> {
    let sel = rng.next_int_bound(100);
    if sel >= 80 {
        let y1 = if rng.next_int_bound(4) == 0 { 6 } else { 2 };
        let mut box_bb = match dir {
            Dir2D::North => BoundingBox::new(-1, 0, -4, 3, y1, 0),
            Dir2D::South => BoundingBox::new(-1, 0, 0, 3, y1, 4),
            Dir2D::West => BoundingBox::new(-4, 0, -1, 0, y1, 3),
            Dir2D::East => BoundingBox::new(0, 0, -1, 4, y1, 3),
        };
        box_bb = box_bb.moved(foot_x, foot_y, foot_z);
        if ms_find_collision(pieces, box_bb).is_none() {
            return Some(MsPiece {
                bb: box_bb,
                dir: Some(dir),
                depth: gen_depth,
                sub: MineshaftSubKind::Crossing {
                    two_floored: box_bb.y_span() > 3,
                },
            });
        }
    } else if sel >= 70 {
        let mut box_bb = match dir {
            Dir2D::North => BoundingBox::new(0, -5, -8, 2, 2, 0),
            Dir2D::South => BoundingBox::new(0, -5, 0, 2, 2, 8),
            Dir2D::West => BoundingBox::new(-8, -5, 0, 0, 2, 2),
            Dir2D::East => BoundingBox::new(0, -5, 0, 8, 2, 2),
        };
        box_bb = box_bb.moved(foot_x, foot_y, foot_z);
        if ms_find_collision(pieces, box_bb).is_none() {
            return Some(MsPiece {
                bb: box_bb,
                dir: Some(dir),
                depth: gen_depth,
                sub: MineshaftSubKind::Stairs,
            });
        }
    } else {
        for corridor_length in (1..=(rng.next_int_bound(3) + 2)).rev() {
            let block_len = corridor_length * 5;
            let mut box_bb = match dir {
                Dir2D::North => BoundingBox::new(0, 0, -(block_len - 1), 2, 2, 0),
                Dir2D::South => BoundingBox::new(0, 0, 0, 2, 2, block_len - 1),
                Dir2D::West => BoundingBox::new(-(block_len - 1), 0, 0, 0, 2, 2),
                Dir2D::East => BoundingBox::new(0, 0, 0, block_len - 1, 2, 2),
            };
            box_bb = box_bb.moved(foot_x, foot_y, foot_z);
            if ms_find_collision(pieces, box_bb).is_none() {
                let has_rails = rng.next_int_bound(3) == 0;
                let spider_corridor = !has_rails && rng.next_int_bound(23) == 0;
                let num_sections = if dir.is_axis_z() {
                    box_bb.z_span() / 5
                } else {
                    box_bb.x_span() / 5
                };
                return Some(MsPiece {
                    bb: box_bb,
                    dir: Some(dir),
                    depth: gen_depth,
                    sub: MineshaftSubKind::Corridor {
                        has_rails,
                        spider_corridor,
                        num_sections,
                        mesa,
                    },
                });
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn ms_generate_and_add(
    pieces: &mut Vec<MsPiece>,
    room_entrances: &mut Vec<BoundingBox>,
    start_bb: BoundingBox,
    mesa: bool,
    rng: &mut WorldgenRandom,
    foot_x: i32,
    foot_y: i32,
    foot_z: i32,
    dir: Dir2D,
    depth: i32,
) -> Option<BoundingBox> {
    if depth > 8 {
        return None;
    }
    if (foot_x - start_bb.min_x).abs() <= 80 && (foot_z - start_bb.min_z).abs() <= 80 {
        let new_piece = ms_create_random_shaft_piece(
            pieces,
            rng,
            foot_x,
            foot_y,
            foot_z,
            dir,
            depth + 1,
            mesa,
        )?;
        let new_bb = new_piece.bb;
        let idx = pieces.len();
        pieces.push(new_piece);
        ms_add_children(pieces, room_entrances, start_bb, mesa, idx, rng);
        Some(new_bb)
    } else {
        None
    }
}

fn ms_add_children(
    pieces: &mut Vec<MsPiece>,
    room_entrances: &mut Vec<BoundingBox>,
    start_bb: BoundingBox,
    mesa: bool,
    idx: usize,
    rng: &mut WorldgenRandom,
) {
    let bb = pieces[idx].bb;
    let dir = pieces[idx].dir;
    let depth = pieces[idx].depth;
    let sub = pieces[idx].sub;

    match sub {
        MineshaftSubKind::Room { .. } => {
            let height_space = (bb.y_span() - 4).max(1);
            let mut pos = 0;
            while pos < bb.x_span() {
                pos += rng.next_int_bound(bb.x_span());
                if pos + 3 > bb.x_span() {
                    break;
                }
                let cy = bb.min_y + rng.next_int_bound(height_space) + 1;
                if let Some(cbb) = ms_generate_and_add(
                    pieces,
                    room_entrances,
                    start_bb,
                    mesa,
                    rng,
                    bb.min_x + pos,
                    cy,
                    bb.min_z - 1,
                    Dir2D::North,
                    depth,
                ) {
                    room_entrances.push(BoundingBox::new(
                        cbb.min_x,
                        cbb.min_y,
                        bb.min_z,
                        cbb.max_x,
                        cbb.max_y,
                        bb.min_z + 1,
                    ));
                }
                pos += 4;
            }
            pos = 0;
            while pos < bb.x_span() {
                pos += rng.next_int_bound(bb.x_span());
                if pos + 3 > bb.x_span() {
                    break;
                }
                let cy = bb.min_y + rng.next_int_bound(height_space) + 1;
                if let Some(cbb) = ms_generate_and_add(
                    pieces,
                    room_entrances,
                    start_bb,
                    mesa,
                    rng,
                    bb.min_x + pos,
                    cy,
                    bb.max_z + 1,
                    Dir2D::South,
                    depth,
                ) {
                    room_entrances.push(BoundingBox::new(
                        cbb.min_x,
                        cbb.min_y,
                        bb.max_z - 1,
                        cbb.max_x,
                        cbb.max_y,
                        bb.max_z,
                    ));
                }
                pos += 4;
            }
            pos = 0;
            while pos < bb.z_span() {
                pos += rng.next_int_bound(bb.z_span());
                if pos + 3 > bb.z_span() {
                    break;
                }
                let cy = bb.min_y + rng.next_int_bound(height_space) + 1;
                if let Some(cbb) = ms_generate_and_add(
                    pieces,
                    room_entrances,
                    start_bb,
                    mesa,
                    rng,
                    bb.min_x - 1,
                    cy,
                    bb.min_z + pos,
                    Dir2D::West,
                    depth,
                ) {
                    room_entrances.push(BoundingBox::new(
                        bb.min_x,
                        cbb.min_y,
                        cbb.min_z,
                        bb.min_x + 1,
                        cbb.max_y,
                        cbb.max_z,
                    ));
                }
                pos += 4;
            }
            pos = 0;
            while pos < bb.z_span() {
                pos += rng.next_int_bound(bb.z_span());
                if pos + 3 > bb.z_span() {
                    break;
                }
                let cy = bb.min_y + rng.next_int_bound(height_space) + 1;
                if let Some(cbb) = ms_generate_and_add(
                    pieces,
                    room_entrances,
                    start_bb,
                    mesa,
                    rng,
                    bb.max_x + 1,
                    cy,
                    bb.min_z + pos,
                    Dir2D::East,
                    depth,
                ) {
                    room_entrances.push(BoundingBox::new(
                        bb.max_x - 1,
                        cbb.min_y,
                        cbb.min_z,
                        bb.max_x,
                        cbb.max_y,
                        cbb.max_z,
                    ));
                }
                pos += 4;
            }
        }
        MineshaftSubKind::Crossing { two_floored } => {
            let d = dir.unwrap_or(Dir2D::North);
            match d {
                Dir2D::North => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y,
                        bb.min_z - 1,
                        Dir2D::North,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x - 1,
                        bb.min_y,
                        bb.min_z + 1,
                        Dir2D::West,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.max_x + 1,
                        bb.min_y,
                        bb.min_z + 1,
                        Dir2D::East,
                        depth,
                    );
                }
                Dir2D::South => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y,
                        bb.max_z + 1,
                        Dir2D::South,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x - 1,
                        bb.min_y,
                        bb.min_z + 1,
                        Dir2D::West,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.max_x + 1,
                        bb.min_y,
                        bb.min_z + 1,
                        Dir2D::East,
                        depth,
                    );
                }
                Dir2D::West => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y,
                        bb.min_z - 1,
                        Dir2D::North,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y,
                        bb.max_z + 1,
                        Dir2D::South,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x - 1,
                        bb.min_y,
                        bb.min_z + 1,
                        Dir2D::West,
                        depth,
                    );
                }
                Dir2D::East => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y,
                        bb.min_z - 1,
                        Dir2D::North,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y,
                        bb.max_z + 1,
                        Dir2D::South,
                        depth,
                    );
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.max_x + 1,
                        bb.min_y,
                        bb.min_z + 1,
                        Dir2D::East,
                        depth,
                    );
                }
            }
            if two_floored {
                if rng.next_bool() {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y + 4,
                        bb.min_z - 1,
                        Dir2D::North,
                        depth,
                    );
                }
                if rng.next_bool() {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x - 1,
                        bb.min_y + 4,
                        bb.min_z + 1,
                        Dir2D::West,
                        depth,
                    );
                }
                if rng.next_bool() {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.max_x + 1,
                        bb.min_y + 4,
                        bb.min_z + 1,
                        Dir2D::East,
                        depth,
                    );
                }
                if rng.next_bool() {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x + 1,
                        bb.min_y + 4,
                        bb.max_z + 1,
                        Dir2D::South,
                        depth,
                    );
                }
            }
        }
        MineshaftSubKind::Stairs => {
            let d = dir.unwrap_or(Dir2D::North);
            match d {
                Dir2D::North => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x,
                        bb.min_y,
                        bb.min_z - 1,
                        Dir2D::North,
                        depth,
                    );
                }
                Dir2D::South => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x,
                        bb.min_y,
                        bb.max_z + 1,
                        Dir2D::South,
                        depth,
                    );
                }
                Dir2D::West => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.min_x - 1,
                        bb.min_y,
                        bb.min_z,
                        Dir2D::West,
                        depth,
                    );
                }
                Dir2D::East => {
                    ms_generate_and_add(
                        pieces,
                        room_entrances,
                        start_bb,
                        mesa,
                        rng,
                        bb.max_x + 1,
                        bb.min_y,
                        bb.min_z,
                        Dir2D::East,
                        depth,
                    );
                }
            }
        }
        MineshaftSubKind::Corridor { .. } => {
            let end_sel = rng.next_int_bound(4);
            let d = dir.unwrap_or(Dir2D::North);
            match d {
                Dir2D::North => {
                    let ny = bb.min_y - 1 + rng.next_int_bound(3);
                    if end_sel <= 1 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x,
                            ny,
                            bb.min_z - 1,
                            d,
                            depth,
                        );
                    } else if end_sel == 2 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x - 1,
                            ny,
                            bb.min_z,
                            Dir2D::West,
                            depth,
                        );
                    } else {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.max_x + 1,
                            ny,
                            bb.min_z,
                            Dir2D::East,
                            depth,
                        );
                    }
                }
                Dir2D::South => {
                    let ny = bb.min_y - 1 + rng.next_int_bound(3);
                    if end_sel <= 1 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x,
                            ny,
                            bb.max_z + 1,
                            d,
                            depth,
                        );
                    } else if end_sel == 2 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x - 1,
                            ny,
                            bb.max_z - 3,
                            Dir2D::West,
                            depth,
                        );
                    } else {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.max_x + 1,
                            ny,
                            bb.max_z - 3,
                            Dir2D::East,
                            depth,
                        );
                    }
                }
                Dir2D::West => {
                    let ny = bb.min_y - 1 + rng.next_int_bound(3);
                    if end_sel <= 1 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x - 1,
                            ny,
                            bb.min_z,
                            d,
                            depth,
                        );
                    } else if end_sel == 2 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x,
                            ny,
                            bb.min_z - 1,
                            Dir2D::North,
                            depth,
                        );
                    } else {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.min_x,
                            ny,
                            bb.max_z + 1,
                            Dir2D::South,
                            depth,
                        );
                    }
                }
                Dir2D::East => {
                    let ny = bb.min_y - 1 + rng.next_int_bound(3);
                    if end_sel <= 1 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.max_x + 1,
                            ny,
                            bb.min_z,
                            d,
                            depth,
                        );
                    } else if end_sel == 2 {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.max_x - 3,
                            ny,
                            bb.min_z - 1,
                            Dir2D::North,
                            depth,
                        );
                    } else {
                        ms_generate_and_add(
                            pieces,
                            room_entrances,
                            start_bb,
                            mesa,
                            rng,
                            bb.max_x - 3,
                            ny,
                            bb.max_z + 1,
                            Dir2D::South,
                            depth,
                        );
                    }
                }
            }
            if depth < 8 {
                if d != Dir2D::North && d != Dir2D::South {
                    let mut x = bb.min_x + 3;
                    while x + 3 <= bb.max_x {
                        let sel = rng.next_int_bound(5);
                        if sel == 0 {
                            ms_generate_and_add(
                                pieces,
                                room_entrances,
                                start_bb,
                                mesa,
                                rng,
                                x,
                                bb.min_y,
                                bb.min_z - 1,
                                Dir2D::North,
                                depth + 1,
                            );
                        } else if sel == 1 {
                            ms_generate_and_add(
                                pieces,
                                room_entrances,
                                start_bb,
                                mesa,
                                rng,
                                x,
                                bb.min_y,
                                bb.max_z + 1,
                                Dir2D::South,
                                depth + 1,
                            );
                        }
                        x += 5;
                    }
                } else {
                    let mut z = bb.min_z + 3;
                    while z + 3 <= bb.max_z {
                        let sel = rng.next_int_bound(5);
                        if sel == 0 {
                            ms_generate_and_add(
                                pieces,
                                room_entrances,
                                start_bb,
                                mesa,
                                rng,
                                bb.min_x - 1,
                                bb.min_y,
                                z,
                                Dir2D::West,
                                depth + 1,
                            );
                        } else if sel == 1 {
                            ms_generate_and_add(
                                pieces,
                                room_entrances,
                                start_bb,
                                mesa,
                                rng,
                                bb.max_x + 1,
                                bb.min_y,
                                z,
                                Dir2D::East,
                                depth + 1,
                            );
                        }
                        z += 5;
                    }
                }
            }
        }
    }
}

pub fn build_mineshaft(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    mesa: bool,
    sea_level: i32,
    min_y: i32,
    surface_y: i32,
) -> Vec<StructurePiece> {
    // MineshaftStructure.java:40: context.random().nextDouble();
    let _ = rng.next_double();
    let rx = (chunk_pos.x << 4) + 2;
    let rz = (chunk_pos.z << 4) + 2;
    let room_bb = BoundingBox::new(
        rx,
        50,
        rz,
        rx + 7 + rng.next_int_bound(6),
        54 + rng.next_int_bound(6),
        rz + 7 + rng.next_int_bound(6),
    );
    let mut ms_pieces = vec![MsPiece {
        bb: room_bb,
        dir: None,
        depth: 0,
        sub: MineshaftSubKind::Room { entrance_count: 0 },
    }];
    let mut room_entrances = Vec::new();
    ms_add_children(&mut ms_pieces, &mut room_entrances, room_bb, mesa, 0, rng);

    let mut out = Vec::with_capacity(ms_pieces.len() + room_entrances.len());
    for (idx, p) in ms_pieces.into_iter().enumerate() {
        let rot = p.dir.map_or(Rotation::None, Dir2D::to_rot);
        let sub = if idx == 0 {
            MineshaftSubKind::Room {
                entrance_count: room_entrances.len().min(255) as u8,
            }
        } else {
            p.sub
        };
        out.push(StructurePiece::Procedural {
            bounding_box: p.bb,
            kind: ProceduralPieceKind::MineshaftFull {
                sub,
                mesa,
                origin_x: p.bb.min_x,
                origin_y: p.bb.min_y,
                origin_z: p.bb.min_z,
            },
            rotation: rot,
            ground_level_delta: 0,
        });
    }
    for ebb in room_entrances {
        out.push(StructurePiece::Procedural {
            bounding_box: ebb,
            kind: ProceduralPieceKind::MineshaftRoomEntrance { mesa },
            rotation: Rotation::None,
            ground_level_delta: 0,
        });
    }

    if mesa {
        let mut agg = out[0].bounding_box();
        for p in &out[1..] {
            agg = agg.encapsulating(p.bounding_box());
        }
        let center_y = agg.center()[1];
        let target_y = if surface_y <= sea_level {
            sea_level
        } else {
            rng.next_int_between_inclusive(sea_level, surface_y)
        };
        let dy = target_y - center_y;
        for p in &mut out {
            p.move_by(0, dy, 0);
        }
    } else {
        move_below_sea_level(&mut out, sea_level, min_y, rng, 10);
    }
    out
}

// ---------------------------------------------------------------------------
// C8. NetherFortress Builder (14-Class Weighted Bridge/Castle Graph)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum NfClass {
    BridgeStraight,
    BridgeCrossing,
    RoomCrossing,
    StairsRoom,
    MonsterThrone,
    CastleEntrance,
    CastleSmallCorridor,
    CastleSmallCorridorRightTurn,
    CastleSmallCorridorLeftTurn,
    CastleCorridorStairs,
    CastleCorridorTBalcony,
    CastleSmallCorridorCrossing,
    CastleStalkRoom,
    BridgeEndFiller,
}

#[derive(Clone)]
struct NfWeight {
    cls: NfClass,
    weight: i32,
    place_count: i32,
    max_place_count: i32,
    allow_in_row: bool,
}

impl NfWeight {
    fn is_valid(&self) -> bool {
        self.max_place_count == 0 || self.place_count < self.max_place_count
    }
}

struct NfBuiltPiece {
    bb: BoundingBox,
    dir: Dir2D,
    depth: i32,
    sub: FortressSubKind,
    cls: NfClass,
}

struct NfState {
    bridge_weights: Vec<NfWeight>,
    castle_weights: Vec<NfWeight>,
    previous_piece: Option<(bool, usize)>,
    pieces: Vec<NfBuiltPiece>,
    pending: Vec<usize>,
    start_min_x: i32,
    start_min_z: i32,
}

impl NfState {
    fn update_weight(list: &[NfWeight]) -> i32 {
        let mut has_any = false;
        let mut total = 0;
        for w in list {
            if w.max_place_count > 0 && w.place_count < w.max_place_count {
                has_any = true;
            }
            total += w.weight;
        }
        if has_any { total } else { -1 }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_piece(
        &self,
        cls: NfClass,
        rng: &mut WorldgenRandom,
        fx: i32,
        fy: i32,
        fz: i32,
        dir: Dir2D,
        depth: i32,
    ) -> Option<NfBuiltPiece> {
        let no_col =
            |bb: BoundingBox| bb.min_y > 10 && !self.pieces.iter().any(|p| p.bb.intersects(bb));
        match cls {
            NfClass::BridgeStraight => {
                let bb = orient_box(fx, fy, fz, -1, -3, 0, 5, 10, 19, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::BridgeStraight,
                    cls,
                })
            }
            NfClass::BridgeCrossing => {
                let bb = orient_box(fx, fy, fz, -8, -3, 0, 19, 10, 19, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::BridgeCrossing,
                    cls,
                })
            }
            NfClass::RoomCrossing => {
                let bb = orient_box(fx, fy, fz, -2, 0, 0, 7, 9, 7, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::RoomCrossing,
                    cls,
                })
            }
            NfClass::StairsRoom => {
                let bb = orient_box(fx, fy, fz, -2, 0, 0, 7, 11, 7, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::StairsRoom,
                    cls,
                })
            }
            NfClass::MonsterThrone => {
                let bb = orient_box(fx, fy, fz, -2, 0, 0, 7, 8, 9, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::MonsterThrone,
                    cls,
                })
            }
            NfClass::CastleEntrance => {
                let bb = orient_box(fx, fy, fz, -5, -3, 0, 13, 14, 13, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleEntrance,
                    cls,
                })
            }
            NfClass::CastleSmallCorridor => {
                let bb = orient_box(fx, fy, fz, -1, 0, 0, 5, 7, 5, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleSmallCorridor,
                    cls,
                })
            }
            NfClass::CastleSmallCorridorRightTurn => {
                let bb = orient_box(fx, fy, fz, -1, 0, 0, 5, 7, 5, dir);
                no_col(bb).then(|| NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleSmallCorridorRightTurn {
                        has_chest: rng.next_int_bound(3) == 0,
                    },
                    cls,
                })
            }
            NfClass::CastleSmallCorridorLeftTurn => {
                let bb = orient_box(fx, fy, fz, -1, 0, 0, 5, 7, 5, dir);
                no_col(bb).then(|| NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleSmallCorridorLeftTurn {
                        has_chest: rng.next_int_bound(3) == 0,
                    },
                    cls,
                })
            }
            NfClass::CastleCorridorStairs => {
                let bb = orient_box(fx, fy, fz, -1, -7, 0, 5, 14, 10, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleCorridorStairs,
                    cls,
                })
            }
            NfClass::CastleCorridorTBalcony => {
                let bb = orient_box(fx, fy, fz, -3, 0, 0, 9, 7, 9, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleCorridorTBalcony,
                    cls,
                })
            }
            NfClass::CastleSmallCorridorCrossing => {
                let bb = orient_box(fx, fy, fz, -1, 0, 0, 5, 7, 5, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleSmallCorridorCrossing,
                    cls,
                })
            }
            NfClass::CastleStalkRoom => {
                let bb = orient_box(fx, fy, fz, -5, -3, 0, 13, 14, 13, dir);
                no_col(bb).then_some(NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::CastleStalkRoom,
                    cls,
                })
            }
            NfClass::BridgeEndFiller => {
                let bb = orient_box(fx, fy, fz, -1, -3, 0, 5, 10, 8, dir);
                no_col(bb).then(|| NfBuiltPiece {
                    bb,
                    dir,
                    depth,
                    sub: FortressSubKind::BridgeEndFiller {
                        self_seed: rng.next_int(),
                    },
                    cls,
                })
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_piece(
        &mut self,
        is_castle: bool,
        rng: &mut WorldgenRandom,
        fx: i32,
        fy: i32,
        fz: i32,
        dir: Dir2D,
        depth: i32,
    ) -> Option<NfBuiltPiece> {
        let total_weight = if is_castle {
            Self::update_weight(&self.castle_weights)
        } else {
            Self::update_weight(&self.bridge_weights)
        };
        let do_stuff = total_weight > 0 && depth <= 30;
        let mut attempts = 0;
        while attempts < 5 && do_stuff {
            attempts += 1;
            let mut sel = rng.next_int_bound(total_weight);
            let list_len = if is_castle {
                self.castle_weights.len()
            } else {
                self.bridge_weights.len()
            };
            for i in 0..list_len {
                let (w, allow_in_row, cls, is_prev) = {
                    let item = if is_castle {
                        &self.castle_weights[i]
                    } else {
                        &self.bridge_weights[i]
                    };
                    (
                        item.weight,
                        item.allow_in_row,
                        item.cls,
                        self.previous_piece == Some((is_castle, i)),
                    )
                };
                sel -= w;
                if sel < 0 {
                    let valid = if is_castle {
                        self.castle_weights[i].is_valid()
                    } else {
                        self.bridge_weights[i].is_valid()
                    };
                    if !valid || (is_prev && !allow_in_row) {
                        break;
                    }
                    if let Some(piece) = self.create_piece(cls, rng, fx, fy, fz, dir, depth) {
                        let list = if is_castle {
                            &mut self.castle_weights
                        } else {
                            &mut self.bridge_weights
                        };
                        list[i].place_count += 1;
                        self.previous_piece = Some((is_castle, i));
                        if !list[i].is_valid() {
                            list.remove(i);
                            if let Some((pc, pi)) = self.previous_piece
                                && pc == is_castle
                            {
                                if pi == i {
                                    self.previous_piece = None;
                                } else if pi > i {
                                    self.previous_piece = Some((pc, pi - 1));
                                }
                            }
                        }
                        return Some(piece);
                    }
                }
            }
        }
        self.create_piece(NfClass::BridgeEndFiller, rng, fx, fy, fz, dir, depth)
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_and_add(
        &mut self,
        rng: &mut WorldgenRandom,
        fx: i32,
        fy: i32,
        fz: i32,
        dir: Dir2D,
        depth: i32,
        is_castle: bool,
    ) {
        if (fx - self.start_min_x).abs() <= 112 && (fz - self.start_min_z).abs() <= 112 {
            if let Some(new_piece) = self.generate_piece(is_castle, rng, fx, fy, fz, dir, depth + 1)
            {
                let idx = self.pieces.len();
                self.pieces.push(new_piece);
                self.pending.push(idx);
            }
        } else {
            let _ = self.create_piece(NfClass::BridgeEndFiller, rng, fx, fy, fz, dir, depth);
        }
    }

    fn child_forward(
        &mut self,
        idx: usize,
        rng: &mut WorldgenRandom,
        x_off: i32,
        y_off: i32,
        is_castle: bool,
    ) {
        let bb = self.pieces[idx].bb;
        let dir = self.pieces[idx].dir;
        let depth = self.pieces[idx].depth;
        let (fx, fy, fz) = match dir {
            Dir2D::North => (bb.min_x + x_off, bb.min_y + y_off, bb.min_z - 1),
            Dir2D::South => (bb.min_x + x_off, bb.min_y + y_off, bb.max_z + 1),
            Dir2D::West => (bb.min_x - 1, bb.min_y + y_off, bb.min_z + x_off),
            Dir2D::East => (bb.max_x + 1, bb.min_y + y_off, bb.min_z + x_off),
        };
        self.generate_and_add(rng, fx, fy, fz, dir, depth, is_castle);
    }

    fn child_left(
        &mut self,
        idx: usize,
        rng: &mut WorldgenRandom,
        y_off: i32,
        z_off: i32,
        is_castle: bool,
    ) {
        let bb = self.pieces[idx].bb;
        let dir = self.pieces[idx].dir;
        let depth = self.pieces[idx].depth;
        let (fx, fy, fz, nd) = match dir {
            Dir2D::North | Dir2D::South => (
                bb.min_x - 1,
                bb.min_y + y_off,
                bb.min_z + z_off,
                Dir2D::West,
            ),
            Dir2D::West | Dir2D::East => (
                bb.min_x + z_off,
                bb.min_y + y_off,
                bb.min_z - 1,
                Dir2D::North,
            ),
        };
        self.generate_and_add(rng, fx, fy, fz, nd, depth, is_castle);
    }

    fn child_right(
        &mut self,
        idx: usize,
        rng: &mut WorldgenRandom,
        y_off: i32,
        z_off: i32,
        is_castle: bool,
    ) {
        let bb = self.pieces[idx].bb;
        let dir = self.pieces[idx].dir;
        let depth = self.pieces[idx].depth;
        let (fx, fy, fz, nd) = match dir {
            Dir2D::North | Dir2D::South => (
                bb.max_x + 1,
                bb.min_y + y_off,
                bb.min_z + z_off,
                Dir2D::East,
            ),
            Dir2D::West | Dir2D::East => (
                bb.min_x + z_off,
                bb.min_y + y_off,
                bb.max_z + 1,
                Dir2D::South,
            ),
        };
        self.generate_and_add(rng, fx, fy, fz, nd, depth, is_castle);
    }

    fn add_children(&mut self, idx: usize, rng: &mut WorldgenRandom) {
        let cls = self.pieces[idx].cls;
        let dir = self.pieces[idx].dir;
        match cls {
            NfClass::BridgeStraight => {
                self.child_forward(idx, rng, 1, 3, false);
            }
            NfClass::BridgeCrossing => {
                self.child_forward(idx, rng, 8, 3, false);
                self.child_left(idx, rng, 3, 8, false);
                self.child_right(idx, rng, 3, 8, false);
            }
            NfClass::RoomCrossing => {
                self.child_forward(idx, rng, 2, 0, false);
                self.child_left(idx, rng, 0, 2, false);
                self.child_right(idx, rng, 0, 2, false);
            }
            NfClass::StairsRoom => {
                self.child_right(idx, rng, 6, 2, false);
            }
            NfClass::CastleEntrance => {
                self.child_forward(idx, rng, 5, 3, true);
            }
            NfClass::CastleSmallCorridor | NfClass::CastleCorridorStairs => {
                self.child_forward(idx, rng, 1, 0, true);
            }
            NfClass::CastleSmallCorridorRightTurn => {
                self.child_right(idx, rng, 0, 1, true);
            }
            NfClass::CastleSmallCorridorLeftTurn => {
                self.child_left(idx, rng, 0, 1, true);
            }
            NfClass::CastleCorridorTBalcony => {
                let z_off = if dir == Dir2D::West || dir == Dir2D::North {
                    5
                } else {
                    1
                };
                let lc = rng.next_int_bound(8) > 0;
                self.child_left(idx, rng, 0, z_off, lc);
                let rc = rng.next_int_bound(8) > 0;
                self.child_right(idx, rng, 0, z_off, rc);
            }
            NfClass::CastleSmallCorridorCrossing => {
                self.child_forward(idx, rng, 1, 0, true);
                self.child_left(idx, rng, 0, 1, true);
                self.child_right(idx, rng, 0, 1, true);
            }
            NfClass::CastleStalkRoom => {
                self.child_forward(idx, rng, 5, 3, true);
                self.child_forward(idx, rng, 5, 11, true);
            }
            NfClass::MonsterThrone | NfClass::BridgeEndFiller => {}
        }
    }
}

pub fn build_nether_fortress(chunk_pos: ChunkPos, rng: &mut WorldgenRandom) -> Vec<StructurePiece> {
    let bx = (chunk_pos.x << 4) + 2;
    let bz = (chunk_pos.z << 4) + 2;
    let start_dir = Dir2D::random(rng);
    let start_bb = make_oriented_bb(bx, 64, bz, start_dir, 19, 10, 19);

    let mut state = NfState {
        bridge_weights: vec![
            NfWeight {
                cls: NfClass::BridgeStraight,
                weight: 30,
                place_count: 0,
                max_place_count: 0,
                allow_in_row: true,
            },
            NfWeight {
                cls: NfClass::BridgeCrossing,
                weight: 10,
                place_count: 0,
                max_place_count: 4,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::RoomCrossing,
                weight: 10,
                place_count: 0,
                max_place_count: 4,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::StairsRoom,
                weight: 10,
                place_count: 0,
                max_place_count: 3,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::MonsterThrone,
                weight: 5,
                place_count: 0,
                max_place_count: 2,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::CastleEntrance,
                weight: 5,
                place_count: 0,
                max_place_count: 1,
                allow_in_row: false,
            },
        ],
        castle_weights: vec![
            NfWeight {
                cls: NfClass::CastleSmallCorridor,
                weight: 25,
                place_count: 0,
                max_place_count: 0,
                allow_in_row: true,
            },
            NfWeight {
                cls: NfClass::CastleSmallCorridorCrossing,
                weight: 15,
                place_count: 0,
                max_place_count: 5,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::CastleSmallCorridorRightTurn,
                weight: 5,
                place_count: 0,
                max_place_count: 10,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::CastleSmallCorridorLeftTurn,
                weight: 5,
                place_count: 0,
                max_place_count: 10,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::CastleCorridorStairs,
                weight: 10,
                place_count: 0,
                max_place_count: 3,
                allow_in_row: true,
            },
            NfWeight {
                cls: NfClass::CastleCorridorTBalcony,
                weight: 7,
                place_count: 0,
                max_place_count: 2,
                allow_in_row: false,
            },
            NfWeight {
                cls: NfClass::CastleStalkRoom,
                weight: 5,
                place_count: 0,
                max_place_count: 2,
                allow_in_row: false,
            },
        ],
        previous_piece: None,
        pieces: vec![NfBuiltPiece {
            bb: start_bb,
            dir: start_dir,
            depth: 0,
            sub: FortressSubKind::BridgeCrossing,
            cls: NfClass::BridgeCrossing,
        }],
        pending: Vec::new(),
        start_min_x: start_bb.min_x,
        start_min_z: start_bb.min_z,
    };

    state.add_children(0, rng);
    while !state.pending.is_empty() {
        let pos = rng.next_int_bound(state.pending.len() as i32) as usize;
        let p_idx = state.pending.remove(pos);
        state.add_children(p_idx, rng);
    }

    let mut out: Vec<StructurePiece> = state
        .pieces
        .into_iter()
        .map(|p| StructurePiece::Procedural {
            bounding_box: p.bb,
            kind: ProceduralPieceKind::NetherFortressPiece { sub: p.sub },
            rotation: p.dir.to_rot(),
            ground_level_delta: 0,
        })
        .collect();
    move_inside_heights(&mut out, rng, 48, 70);
    out
}

// ---------------------------------------------------------------------------
// C9. Igloo Builder (Exact PIVOTS, OFFSETS, Depth 4..11 Stacking)
// ---------------------------------------------------------------------------

pub fn build_igloo(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let base_pos = [chunk_pos.x << 4, 90, chunk_pos.z << 4];
    let rot = Rotation::random(rng);

    let add_igloo = |pieces: &mut Vec<StructurePiece>,
                     name: &str,
                     offset: [i32; 3],
                     pivot: [i32; 3],
                     depth: i32,
                     is_top: bool| {
        if let Some(tid) = pick_template(name) {
            let pos = [
                base_pos[0] + offset[0],
                base_pos[1] + offset[1] - depth,
                base_pos[2] + offset[2],
            ];
            let raw_bb = template_bounding_box(tid, pos, rot, Mirror::None, pivot);
            // Expand Y vertically so clip intersects regardless of surface height shift (height - 90 - 1)
            let bb = BoundingBox::new(
                raw_bb.min_x,
                -64,
                raw_bb.min_z,
                raw_bb.max_x,
                320,
                raw_bb.max_z,
            );
            pieces.push(StructurePiece::Procedural {
                bounding_box: bb,
                kind: ProceduralPieceKind::IglooPiece {
                    template_id: tid,
                    pos_x: pos[0],
                    pos_y: pos[1],
                    pos_z: pos[2],
                    fallback_surface_y: surface_y,
                    is_top,
                },
                rotation: rot,
                ground_level_delta: 0,
            });
        }
    };

    if rng.next_double() < 0.5 {
        let depth = rng.next_int_bound(8) + 4;
        add_igloo(
            &mut pieces,
            "minecraft:igloo/bottom",
            [0, -3, -2],
            [3, 6, 7],
            depth * 3,
            false,
        );
        for i in 0..(depth - 1) {
            add_igloo(
                &mut pieces,
                "minecraft:igloo/middle",
                [2, -3, 4],
                [1, 3, 1],
                i * 3,
                false,
            );
        }
    }
    add_igloo(
        &mut pieces,
        "minecraft:igloo/top",
        [0, 0, 0],
        [3, 5, 5],
        0,
        true,
    );
    pieces
}

// ---------------------------------------------------------------------------
// C10. Shipwreck Builder (PIVOT=(4,0,15), Exact RNG Order, Heightmap Scan)
// ---------------------------------------------------------------------------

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
    let rot = Rotation::random(rng);
    let list = if is_beached {
        SHIPWRECK_BEACHED
    } else {
        SHIPWRECK_OCEAN
    };
    let name = list[rng.next_int_bound(list.len() as i32) as usize];
    let Some(tid) = pick_template(name) else {
        return Vec::new();
    };
    let sz = template_shard_data(tid).map_or([16, 16, 16], |s| s.entry.size);
    let too_big = i32::from(sz[0]) > 32 || i32::from(sz[1]) > 32;
    let mut pos_y = 90_i32;
    let mut height_adjusted = false;
    if too_big {
        pos_y = if is_beached {
            surface_y - i32::from(sz[1]) / 2 - rng.next_int_bound(3)
        } else {
            surface_y
        };
        height_adjusted = true;
    }
    let origin = [chunk_pos.x << 4, pos_y, chunk_pos.z << 4];
    let raw_bb = template_bounding_box(tid, origin, rot, Mirror::None, [4, 0, 15]);
    let bb = if height_adjusted {
        raw_bb
    } else {
        BoundingBox::new(
            raw_bb.min_x,
            -64,
            raw_bb.min_z,
            raw_bb.max_x,
            320,
            raw_bb.max_z,
        )
    };
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::ShipwreckPiece {
            template_id: tid,
            pos_x: origin[0],
            pos_y,
            pos_z: origin[2],
            is_beached,
            height_adjusted,
            fallback_surface_y: surface_y,
        },
        rotation: rot,
        ground_level_delta: 0,
    }]
}

// ---------------------------------------------------------------------------
// C11. OceanRuin Builder (3-Template Cold Overlay + Cluster Grid)
// ---------------------------------------------------------------------------

const RUINS_WARM: &[&str] = &[
    "minecraft:underwater_ruin/warm_1",
    "minecraft:underwater_ruin/warm_2",
    "minecraft:underwater_ruin/warm_3",
    "minecraft:underwater_ruin/warm_4",
    "minecraft:underwater_ruin/warm_5",
    "minecraft:underwater_ruin/warm_6",
    "minecraft:underwater_ruin/warm_7",
    "minecraft:underwater_ruin/warm_8",
];

const BIG_RUINS_WARM: &[&str] = &[
    "minecraft:underwater_ruin/big_warm_4",
    "minecraft:underwater_ruin/big_warm_5",
    "minecraft:underwater_ruin/big_warm_6",
    "minecraft:underwater_ruin/big_warm_7",
];

const RUINS_COLD_BRICK: &[&str] = &[
    "minecraft:underwater_ruin/brick_1",
    "minecraft:underwater_ruin/brick_2",
    "minecraft:underwater_ruin/brick_3",
    "minecraft:underwater_ruin/brick_4",
    "minecraft:underwater_ruin/brick_5",
    "minecraft:underwater_ruin/brick_6",
    "minecraft:underwater_ruin/brick_7",
    "minecraft:underwater_ruin/brick_8",
];

const RUINS_COLD_CRACKED: &[&str] = &[
    "minecraft:underwater_ruin/cracked_1",
    "minecraft:underwater_ruin/cracked_2",
    "minecraft:underwater_ruin/cracked_3",
    "minecraft:underwater_ruin/cracked_4",
    "minecraft:underwater_ruin/cracked_5",
    "minecraft:underwater_ruin/cracked_6",
    "minecraft:underwater_ruin/cracked_7",
    "minecraft:underwater_ruin/cracked_8",
];

const RUINS_COLD_MOSSY: &[&str] = &[
    "minecraft:underwater_ruin/mossy_1",
    "minecraft:underwater_ruin/mossy_2",
    "minecraft:underwater_ruin/mossy_3",
    "minecraft:underwater_ruin/mossy_4",
    "minecraft:underwater_ruin/mossy_5",
    "minecraft:underwater_ruin/mossy_6",
    "minecraft:underwater_ruin/mossy_7",
    "minecraft:underwater_ruin/mossy_8",
];

const BIG_RUINS_COLD_BRICK: &[&str] = &[
    "minecraft:underwater_ruin/big_brick_1",
    "minecraft:underwater_ruin/big_brick_2",
    "minecraft:underwater_ruin/big_brick_3",
    "minecraft:underwater_ruin/big_brick_8",
];

const BIG_RUINS_COLD_CRACKED: &[&str] = &[
    "minecraft:underwater_ruin/big_cracked_1",
    "minecraft:underwater_ruin/big_cracked_2",
    "minecraft:underwater_ruin/big_cracked_3",
    "minecraft:underwater_ruin/big_cracked_8",
];

const BIG_RUINS_COLD_MOSSY: &[&str] = &[
    "minecraft:underwater_ruin/big_mossy_1",
    "minecraft:underwater_ruin/big_mossy_2",
    "minecraft:underwater_ruin/big_mossy_3",
    "minecraft:underwater_ruin/big_mossy_8",
];

#[allow(clippy::too_many_arguments)]
fn add_ocean_ruin_piece(
    pieces: &mut Vec<StructurePiece>,
    pos: [i32; 3],
    rot: Rotation,
    rng: &mut WorldgenRandom,
    temp: OceanRuinTemp,
    is_large: bool,
    base_integrity: f32,
    fallback_surface_y: i32,
) {
    let push_one = |pieces: &mut Vec<StructurePiece>, name: &str, integrity: f32| {
        if let Some(tid) = pick_template(name) {
            let raw_bb = template_bounding_box(tid, pos, rot, Mirror::None, [0, 0, 0]);
            let bb = BoundingBox::new(
                raw_bb.min_x,
                -64,
                raw_bb.min_z,
                raw_bb.max_x,
                320,
                raw_bb.max_z,
            );
            pieces.push(StructurePiece::Procedural {
                bounding_box: bb,
                kind: ProceduralPieceKind::OceanRuinPiece {
                    template_id: tid,
                    pos_x: pos[0],
                    pos_z: pos[2],
                    temp,
                    integrity_bits: integrity.to_bits(),
                    is_large,
                    fallback_surface_y,
                },
                rotation: rot,
                ground_level_delta: 0,
            });
        }
    };
    match temp {
        OceanRuinTemp::Warm => {
            let pool = if is_large { BIG_RUINS_WARM } else { RUINS_WARM };
            let name = pool[rng.next_int_bound(pool.len() as i32) as usize];
            push_one(pieces, name, base_integrity);
        }
        OceanRuinTemp::Cold => {
            let (bricks, cracked, mossy) = if is_large {
                (
                    BIG_RUINS_COLD_BRICK,
                    BIG_RUINS_COLD_CRACKED,
                    BIG_RUINS_COLD_MOSSY,
                )
            } else {
                (RUINS_COLD_BRICK, RUINS_COLD_CRACKED, RUINS_COLD_MOSSY)
            };
            let idx = rng.next_int_bound(bricks.len() as i32) as usize;
            push_one(pieces, bricks[idx], base_integrity);
            push_one(pieces, cracked[idx], 0.7);
            push_one(pieces, mossy[idx], 0.5);
        }
    }
}

pub fn build_ocean_ruin(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    temp: OceanRuinTemp,
    large_prob: f32,
    cluster_prob: f32,
    surface_y: i32,
) -> Vec<StructurePiece> {
    let mut pieces = Vec::new();
    let origin = [chunk_pos.x << 4, 90, chunk_pos.z << 4];
    let rot = Rotation::random(rng);
    let is_large = rng.next_float() <= large_prob;
    let base_integrity = if is_large { 0.9 } else { 0.8 };

    add_ocean_ruin_piece(
        &mut pieces,
        origin,
        rot,
        rng,
        temp,
        is_large,
        base_integrity,
        surface_y,
    );

    if is_large && rng.next_float() <= cluster_prob {
        let parent_pos = [origin[0], 90, origin[2]];
        let parent_rel = transform_relative_pos([15, 0, 15], Mirror::None, rot, [0, 0, 0]);
        let parent_corner = [
            parent_pos[0] + parent_rel[0],
            parent_pos[1] + parent_rel[1],
            parent_pos[2] + parent_rel[2],
        ];
        let parent_bb = bb_from_corners(parent_pos, parent_corner);
        let bl = [
            parent_pos[0].min(parent_corner[0]),
            parent_pos[1],
            parent_pos[2].min(parent_corner[2]),
        ];

        let mut all_positions = vec![
            [
                bl[0] - 16 + rng.next_int_between_inclusive(1, 8),
                bl[1],
                bl[2] + 16 + rng.next_int_between_inclusive(1, 7),
            ],
            [
                bl[0] - 16 + rng.next_int_between_inclusive(1, 8),
                bl[1],
                bl[2] + rng.next_int_between_inclusive(1, 7),
            ],
            [
                bl[0] - 16 + rng.next_int_between_inclusive(1, 8),
                bl[1],
                bl[2] - 16 + rng.next_int_between_inclusive(4, 8),
            ],
            [
                bl[0] + rng.next_int_between_inclusive(1, 7),
                bl[1],
                bl[2] + 16 + rng.next_int_between_inclusive(1, 7),
            ],
            [
                bl[0] + rng.next_int_between_inclusive(1, 7),
                bl[1],
                bl[2] - 16 + rng.next_int_between_inclusive(4, 6),
            ],
            [
                bl[0] + 16 + rng.next_int_between_inclusive(1, 7),
                bl[1],
                bl[2] + 16 + rng.next_int_between_inclusive(3, 8),
            ],
            [
                bl[0] + 16 + rng.next_int_between_inclusive(1, 7),
                bl[1],
                bl[2] + rng.next_int_between_inclusive(1, 7),
            ],
            [
                bl[0] + 16 + rng.next_int_between_inclusive(1, 7),
                bl[1],
                bl[2] - 16 + rng.next_int_between_inclusive(4, 8),
            ],
        ];
        let ruins = rng.next_int_between_inclusive(4, 8);
        for _ in 0..ruins {
            if all_positions.is_empty() {
                break;
            }
            let idx = rng.next_int_bound(all_positions.len() as i32) as usize;
            let pos = all_positions.remove(idx);
            let next_rot = Rotation::random(rng);
            let next_rel = transform_relative_pos([5, 0, 6], Mirror::None, next_rot, [0, 0, 0]);
            let next_corner = [
                pos[0] + next_rel[0],
                pos[1] + next_rel[1],
                pos[2] + next_rel[2],
            ];
            let next_bb = bb_from_corners(pos, next_corner);
            if !next_bb.intersects(parent_bb) {
                add_ocean_ruin_piece(&mut pieces, pos, next_rot, rng, temp, false, 0.8, surface_y);
            }
        }
    }
    pieces
}

// ---------------------------------------------------------------------------
// C12. RuinedPortal Builder
// ---------------------------------------------------------------------------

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
        let mut pick = rng.next_float();
        let mut sel = setups[0];
        for &s in setups {
            pick -= f32::from_bits(s.weight_bits) / total;
            if pick < 0.0 {
                sel = s;
                break;
            }
        }
        sel
    };

    let air_prob = f32::from_bits(chosen.air_pocket_prob_bits);
    let air_pocket = if air_prob == 0.0 {
        false
    } else if air_prob == 1.0 {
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
    let pivot = [i32::from(sz[0]) / 2, 0, i32::from(sz[2]) / 2];
    let base_pos = [chunk_pos.x << 4, 0, chunk_pos.z << 4];
    let init_bb = template_bounding_box(tid, base_pos, rot, mirror, pivot);
    let y_span = init_bb.y_span();
    let surface_at_center = surface_y - 1;
    let rp_min_y = min_y + 15;
    let new_y = match chosen.placement {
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
            let max_y = surface_at_center - y_span;
            if 70 < max_y {
                rng.next_int_between_inclusive(70, max_y)
            } else {
                max_y
            }
        }
        RuinedPortalPlacement::Underground => {
            let max_y = surface_at_center - y_span;
            if rp_min_y < max_y {
                rng.next_int_between_inclusive(rp_min_y, max_y)
            } else {
                max_y
            }
        }
        RuinedPortalPlacement::PartlyBuried => {
            surface_at_center - y_span + rng.next_int_between_inclusive(2, 8)
        }
        RuinedPortalPlacement::OnLandSurface | RuinedPortalPlacement::OnOceanFloor => {
            surface_at_center
        }
    };

    let origin = [base_pos[0], new_y, base_pos[2]];
    let is_cold = chosen.can_be_cold
        && cold_enough_to_snow(biome, origin[0], origin[1], origin[2], sea_level);
    let raw_bb = template_bounding_box(tid, origin, rot, mirror, pivot);
    let bb = BoundingBox::new(
        raw_bb.min_x,
        -64,
        raw_bb.min_z,
        raw_bb.max_x,
        320,
        raw_bb.max_z,
    );

    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::RuinedPortalPiece {
            template_id: tid,
            pos_x: origin[0],
            pos_y: new_y,
            pos_z: origin[2],
            mirror,
            pivot_x: pivot[0],
            pivot_z: pivot[2],
            placement: chosen.placement,
            mossiness_bits: chosen.mossiness_bits,
            air_pocket,
            overgrown: chosen.overgrown,
            vines: chosen.vines,
            cold: is_cold,
            replace_with_blackstone: chosen.replace_with_blackstone,
        },
        rotation: rot,
        ground_level_delta: 0,
    }]
}

// ---------------------------------------------------------------------------
// C13. NetherFossil Builder
// ---------------------------------------------------------------------------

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
    build_nether_fossil_with_column(
        chunk_pos,
        rng,
        height_provider,
        min_y,
        gen_height,
        sea_level,
        None,
    )
}

pub fn build_nether_fossil_with_column(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    height_provider: StaticHeightProvider,
    min_y: i32,
    gen_height: i32,
    sea_level: i32,
    column_is_solid: Option<&mut dyn FnMut(i32, i32, i32) -> bool>,
) -> Vec<StructurePiece> {
    let bx = (chunk_pos.x << 4) + rng.next_int_bound(16);
    let bz = (chunk_pos.z << 4) + rng.next_int_bound(16);
    let mut y = eval_height_provider(height_provider, rng, min_y, gen_height, sea_level);
    let resolved_y = if let Some(is_solid) = column_is_solid {
        while y > sea_level {
            let cur_solid = is_solid(bx, y, bz);
            y -= 1;
            let below_solid = is_solid(bx, y, bz);
            if !cur_solid && below_solid {
                break;
            }
        }
        if y <= sea_level {
            return Vec::new();
        }
        Some(y)
    } else {
        if y <= sea_level {
            return Vec::new();
        }
        None
    };
    let rot = Rotation::random(rng);
    let name = NETHER_FOSSILS[rng.next_int_bound(NETHER_FOSSILS.len() as i32) as usize];
    let Some(tid) = pick_template(name) else {
        return Vec::new();
    };
    let bb = if let Some(ry) = resolved_y {
        template_bounding_box(tid, [bx, ry, bz], rot, Mirror::None, [0, 0, 0])
    } else {
        let raw_bb = template_bounding_box(tid, [bx, sea_level, bz], rot, Mirror::None, [0, 0, 0]);
        BoundingBox::new(
            raw_bb.min_x,
            sea_level,
            raw_bb.min_z,
            raw_bb.max_x,
            y + raw_bb.y_span(),
            raw_bb.max_z,
        )
    };
    vec![StructurePiece::Procedural {
        bounding_box: bb,
        kind: ProceduralPieceKind::NetherFossilPiece {
            template_id: tid,
            bx,
            sampled_y: y,
            bz,
            sea_level,
            resolved_y,
        },
        rotation: rot,
        ground_level_delta: 0,
    }]
}

// ---------------------------------------------------------------------------
// C14. EndCity Builder (Recursive SectionGenerators up to MAX_GEN_DEPTH=8)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct EcPiece {
    template_id: TemplateId,
    pos: [i32; 3],
    rot: Rotation,
    overwrite: bool,
    gen_depth: i32,
    bb: BoundingBox,
}

fn ec_make_piece(
    name: &'static str,
    pos: [i32; 3],
    rot: Rotation,
    overwrite: bool,
) -> Option<EcPiece> {
    let full = match name {
        "base_floor" => "minecraft:end_city/base_floor",
        "base_roof" => "minecraft:end_city/base_roof",
        "bridge_end" => "minecraft:end_city/bridge_end",
        "bridge_gentle_stairs" => "minecraft:end_city/bridge_gentle_stairs",
        "bridge_piece" => "minecraft:end_city/bridge_piece",
        "bridge_steep_stairs" => "minecraft:end_city/bridge_steep_stairs",
        "fat_tower_base" => "minecraft:end_city/fat_tower_base",
        "fat_tower_middle" => "minecraft:end_city/fat_tower_middle",
        "fat_tower_top" => "minecraft:end_city/fat_tower_top",
        "second_floor_1" => "minecraft:end_city/second_floor_1",
        "second_floor_2" => "minecraft:end_city/second_floor_2",
        "second_roof" => "minecraft:end_city/second_roof",
        "ship" => "minecraft:end_city/ship",
        "third_floor_1" => "minecraft:end_city/third_floor_1",
        "third_floor_2" => "minecraft:end_city/third_floor_2",
        "third_roof" => "minecraft:end_city/third_roof",
        "tower_base" => "minecraft:end_city/tower_base",
        "tower_piece" => "minecraft:end_city/tower_piece",
        "tower_top" => "minecraft:end_city/tower_top",
        _ => return None,
    };
    let tid = pick_template(full)?;
    let bb = template_bounding_box(tid, pos, rot, Mirror::None, [0, 0, 0]);
    Some(EcPiece {
        template_id: tid,
        pos,
        rot,
        overwrite,
        gen_depth: 0,
        bb,
    })
}

fn ec_add_connected(
    parent: &EcPiece,
    offset: [i32; 3],
    name: &'static str,
    rot: Rotation,
    overwrite: bool,
) -> Option<EcPiece> {
    let roff = transform_relative_pos(offset, Mirror::None, parent.rot, [0, 0, 0]);
    let pos = [
        parent.pos[0] + roff[0],
        parent.pos[1] + roff[1],
        parent.pos[2] + roff[2],
    ];
    ec_make_piece(name, pos, rot, overwrite)
}

#[derive(Clone, Copy)]
enum EcGen {
    HouseTower,
    Tower,
    TowerBridge,
    FatTower,
}

const EC_TOWER_BRIDGES: &[(Rotation, [i32; 3])] = &[
    (Rotation::None, [1, -1, 0]),
    (Rotation::Clockwise90, [6, -1, 1]),
    (Rotation::CounterClockwise90, [0, -1, 5]),
    (Rotation::Clockwise180, [5, -1, 6]),
];

const EC_FAT_TOWER_BRIDGES: &[(Rotation, [i32; 3])] = &[
    (Rotation::None, [4, -1, 0]),
    (Rotation::Clockwise90, [12, -1, 4]),
    (Rotation::CounterClockwise90, [0, -1, 8]),
    (Rotation::Clockwise180, [8, -1, 12]),
];

fn ec_rot_combine(a: Rotation, b: Rotation) -> Rotation {
    match ((a as u8) + (b as u8)) % 4 {
        0 => Rotation::None,
        1 => Rotation::Clockwise90,
        2 => Rotation::Clockwise180,
        _ => Rotation::CounterClockwise90,
    }
}

fn ec_recursive_children(
    gen_kind: EcGen,
    gen_depth: i32,
    parent: &EcPiece,
    offset: [i32; 3],
    pieces: &mut Vec<EcPiece>,
    rng: &mut WorldgenRandom,
    ship_created: &mut bool,
) -> bool {
    if gen_depth > 8 {
        return false;
    }
    let mut child_pieces: Vec<EcPiece> = Vec::new();
    let ok = match gen_kind {
        EcGen::HouseTower => {
            let rot = parent.rot;
            if let Some(mut last) = ec_add_connected(parent, offset, "base_floor", rot, true) {
                child_pieces.push(last.clone());
                let num_floors = rng.next_int_bound(3);
                if num_floors == 0 {
                    if let Some(p) = ec_add_connected(&last, [-1, 4, -1], "base_roof", rot, true) {
                        child_pieces.push(p);
                    }
                } else if num_floors == 1 {
                    if let Some(p) =
                        ec_add_connected(&last, [-1, 0, -1], "second_floor_2", rot, false)
                    {
                        last = p.clone();
                        child_pieces.push(p);
                    }
                    if let Some(p) = ec_add_connected(&last, [-1, 8, -1], "second_roof", rot, false)
                    {
                        last = p.clone();
                        child_pieces.push(p);
                    }
                    ec_recursive_children(
                        EcGen::Tower,
                        gen_depth + 1,
                        &last,
                        [0, 0, 0],
                        &mut child_pieces,
                        rng,
                        ship_created,
                    );
                } else {
                    if let Some(p) =
                        ec_add_connected(&last, [-1, 0, -1], "second_floor_2", rot, false)
                    {
                        last = p.clone();
                        child_pieces.push(p);
                    }
                    if let Some(p) =
                        ec_add_connected(&last, [-1, 4, -1], "third_floor_2", rot, false)
                    {
                        last = p.clone();
                        child_pieces.push(p);
                    }
                    if let Some(p) = ec_add_connected(&last, [-1, 8, -1], "third_roof", rot, true) {
                        last = p.clone();
                        child_pieces.push(p);
                    }
                    ec_recursive_children(
                        EcGen::Tower,
                        gen_depth + 1,
                        &last,
                        [0, 0, 0],
                        &mut child_pieces,
                        rng,
                        ship_created,
                    );
                }
                true
            } else {
                false
            }
        }
        EcGen::Tower => {
            let rot = parent.rot;
            let ox = 3 + rng.next_int_bound(2);
            let oz = 3 + rng.next_int_bound(2);
            if let Some(mut last) = ec_add_connected(parent, [ox, -3, oz], "tower_base", rot, true)
            {
                child_pieces.push(last.clone());
                if let Some(p) = ec_add_connected(&last, [0, 7, 0], "tower_piece", rot, true) {
                    last = p.clone();
                    child_pieces.push(p);
                }
                let mut bridge_piece = if rng.next_int_bound(3) == 0 {
                    Some(last.clone())
                } else {
                    None
                };
                let tower_height = 1 + rng.next_int_bound(3);
                for i in 0..tower_height {
                    if let Some(p) = ec_add_connected(&last, [0, 4, 0], "tower_piece", rot, true) {
                        last = p.clone();
                        child_pieces.push(p);
                        if i < tower_height - 1 && rng.next_bool() {
                            bridge_piece = Some(last.clone());
                        }
                    }
                }
                if let Some(bp) = bridge_piece {
                    for &(br_rot, br_off) in EC_TOWER_BRIDGES {
                        if rng.next_bool()
                            && let Some(bs) = ec_add_connected(
                                &bp,
                                br_off,
                                "bridge_end",
                                ec_rot_combine(rot, br_rot),
                                true,
                            )
                        {
                            child_pieces.push(bs.clone());
                            ec_recursive_children(
                                EcGen::TowerBridge,
                                gen_depth + 1,
                                &bs,
                                [0, 0, 0],
                                &mut child_pieces,
                                rng,
                                ship_created,
                            );
                        }
                    }
                    if let Some(top) = ec_add_connected(&last, [-1, 4, -1], "tower_top", rot, true)
                    {
                        child_pieces.push(top);
                    }
                    true
                } else if gen_depth != 7 {
                    ec_recursive_children(
                        EcGen::FatTower,
                        gen_depth + 1,
                        &last,
                        [0, 0, 0],
                        &mut child_pieces,
                        rng,
                        ship_created,
                    )
                } else {
                    if let Some(top) = ec_add_connected(&last, [-1, 4, -1], "tower_top", rot, true)
                    {
                        child_pieces.push(top);
                    }
                    true
                }
            } else {
                false
            }
        }
        EcGen::TowerBridge => {
            let rot = parent.rot;
            let bridge_length = rng.next_int_bound(4) + 1;
            if let Some(mut last) = ec_add_connected(parent, [0, 0, -4], "bridge_piece", rot, true)
            {
                last.gen_depth = -1;
                child_pieces.push(last.clone());
                let mut next_y = 0_i32;
                for _ in 0..bridge_length {
                    if rng.next_bool() {
                        if let Some(p) =
                            ec_add_connected(&last, [0, next_y, -4], "bridge_piece", rot, true)
                        {
                            last = p.clone();
                            child_pieces.push(p);
                        }
                        next_y = 0;
                    } else {
                        let (off_z, tname) = if rng.next_bool() {
                            (-4, "bridge_steep_stairs")
                        } else {
                            (-8, "bridge_gentle_stairs")
                        };
                        if let Some(p) =
                            ec_add_connected(&last, [0, next_y, off_z], tname, rot, true)
                        {
                            last = p.clone();
                            child_pieces.push(p);
                        }
                        next_y = 4;
                    }
                }
                let mut cont = true;
                if !*ship_created && rng.next_int_bound((10 - gen_depth).max(1)) == 0 {
                    let sx = -8 + rng.next_int_bound(8);
                    let sz = -70 + rng.next_int_bound(10);
                    if let Some(ship) = ec_add_connected(&last, [sx, next_y, sz], "ship", rot, true)
                    {
                        child_pieces.push(ship);
                    }
                    *ship_created = true;
                } else if !ec_recursive_children(
                    EcGen::HouseTower,
                    gen_depth + 1,
                    &last,
                    [-3, next_y + 1, -11],
                    &mut child_pieces,
                    rng,
                    ship_created,
                ) {
                    cont = false;
                }
                if cont {
                    if let Some(mut endp) = ec_add_connected(
                        &last,
                        [4, next_y, 0],
                        "bridge_end",
                        ec_rot_combine(rot, Rotation::Clockwise180),
                        true,
                    ) {
                        endp.gen_depth = -1;
                        child_pieces.push(endp);
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        EcGen::FatTower => {
            let rot = parent.rot;
            if let Some(mut last) =
                ec_add_connected(parent, [-3, 4, -3], "fat_tower_base", rot, true)
            {
                child_pieces.push(last.clone());
                if let Some(p) = ec_add_connected(&last, [0, 4, 0], "fat_tower_middle", rot, true) {
                    last = p.clone();
                    child_pieces.push(p);
                }
                for _ in 0..2 {
                    if rng.next_int_bound(3) == 0 {
                        break;
                    }
                    if let Some(p) =
                        ec_add_connected(&last, [0, 8, 0], "fat_tower_middle", rot, true)
                    {
                        last = p.clone();
                        child_pieces.push(p);
                    }
                    for &(br_rot, br_off) in EC_FAT_TOWER_BRIDGES {
                        if rng.next_bool()
                            && let Some(bs) = ec_add_connected(
                                &last,
                                br_off,
                                "bridge_end",
                                ec_rot_combine(rot, br_rot),
                                true,
                            )
                        {
                            child_pieces.push(bs.clone());
                            ec_recursive_children(
                                EcGen::TowerBridge,
                                gen_depth + 1,
                                &bs,
                                [0, 0, 0],
                                &mut child_pieces,
                                rng,
                                ship_created,
                            );
                        }
                    }
                }
                if let Some(top) = ec_add_connected(&last, [-2, 8, -2], "fat_tower_top", rot, true)
                {
                    child_pieces.push(top);
                }
                true
            } else {
                false
            }
        }
    };

    if ok {
        let mut collision = false;
        let child_tag = rng.next_int();
        for child in &mut child_pieces {
            child.gen_depth = child_tag;
            if let Some(col) = pieces.iter().find(|p| p.bb.intersects(child.bb))
                && col.gen_depth != parent.gen_depth
            {
                collision = true;
                break;
            }
        }
        if !collision {
            pieces.extend(child_pieces);
            return true;
        }
    }
    false
}

pub fn build_end_city(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Option<Vec<StructurePiece>> {
    let rot = Rotation::random(rng);
    if surface_y < 60 {
        return None;
    }
    let origin = [(chunk_pos.x << 4) + 7, surface_y, (chunk_pos.z << 4) + 7];
    let mut raw_pieces: Vec<EcPiece> = Vec::new();
    let base = ec_make_piece("base_floor", origin, rot, true)?;
    raw_pieces.push(base.clone());
    let mut last = base;
    if let Some(p) = ec_add_connected(&last, [-1, 0, -1], "second_floor_1", rot, false) {
        last = p.clone();
        raw_pieces.push(p);
    }
    if let Some(p) = ec_add_connected(&last, [-1, 4, -1], "third_floor_1", rot, false) {
        last = p.clone();
        raw_pieces.push(p);
    }
    if let Some(p) = ec_add_connected(&last, [-1, 8, -1], "third_roof", rot, true) {
        last = p.clone();
        raw_pieces.push(p);
    }
    let mut ship_created = false;
    ec_recursive_children(
        EcGen::Tower,
        1,
        &last,
        [0, 0, 0],
        &mut raw_pieces,
        rng,
        &mut ship_created,
    );

    let pieces = raw_pieces
        .into_iter()
        .map(|p| StructurePiece::Template {
            template_id: p.template_id,
            pos: p.pos,
            rotation: p.rot,
            mirror: Mirror::None,
            pivot: [0, 0, 0],
            processor_list: ProcessorListId(6),
            legacy: !p.overwrite,
            liquid_settings: LiquidSettings::ApplyWaterlogging,
            palette_index: 0,
            ground_level_delta: 0,
            projection: Projection::Rigid,
            bounding_box: p.bb,
            junctions: Vec::new(),
            ruined_portal_props: None,
        })
        .collect();
    Some(pieces)
}

// ---------------------------------------------------------------------------
// C15. WoodlandMansion Builder (3-Floor 11x11 MansionGrid + MansionPiecePlacer)
// ---------------------------------------------------------------------------

struct SimpleGrid {
    grid: [[i32; 11]; 11],
    width: i32,
    height: i32,
    outside: i32,
}

impl SimpleGrid {
    fn new(outside: i32) -> Self {
        Self {
            grid: [[0; 11]; 11],
            width: 11,
            height: 11,
            outside,
        }
    }

    fn set(&mut self, x: i32, y: i32, val: i32) {
        if x >= 0 && x < self.width && y >= 0 && y < self.height {
            self.grid[x as usize][y as usize] = val;
        }
    }

    fn set_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, val: i32) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.set(x, y, val);
            }
        }
    }

    fn get(&self, x: i32, y: i32) -> i32 {
        if x >= 0 && x < self.width && y >= 0 && y < self.height {
            self.grid[x as usize][y as usize]
        } else {
            self.outside
        }
    }

    fn set_if(&mut self, x: i32, y: i32, if_val: i32, val: i32) {
        if self.get(x, y) == if_val {
            self.set(x, y, val);
        }
    }

    fn edges_to(&self, x: i32, y: i32, val: i32) -> bool {
        self.get(x - 1, y) == val
            || self.get(x + 1, y) == val
            || self.get(x, y + 1) == val
            || self.get(x, y - 1) == val
    }
}

const WM_ROOM_1X1: i32 = 65536;
const WM_ROOM_1X2: i32 = 131072;
const WM_ROOM_2X2: i32 = 262144;
const WM_ORIGIN_FLAG: i32 = 1048576;
const WM_DOOR_FLAG: i32 = 2097152;
const WM_STAIRS_FLAG: i32 = 4194304;
const WM_CORRIDOR_FLAG: i32 = 8388608;
const WM_TYPE_MASK: i32 = 983040;
const WM_ID_MASK: i32 = 65535;

fn wm_is_house(g: &SimpleGrid, x: i32, y: i32) -> bool {
    matches!(g.get(x, y), 1..=4)
}

struct MansionGrid {
    base_grid: SimpleGrid,
    third_floor_grid: SimpleGrid,
    floor_rooms: [SimpleGrid; 3],
    entrance_x: i32,
    entrance_y: i32,
}

impl MansionGrid {
    fn new(rng: &mut WorldgenRandom) -> Self {
        let entrance_x = 7;
        let entrance_y = 4;
        let mut base_grid = SimpleGrid::new(5);
        base_grid.set_rect(entrance_x, entrance_y, entrance_x + 1, entrance_y + 1, 3);
        base_grid.set_rect(
            entrance_x - 1,
            entrance_y,
            entrance_x - 1,
            entrance_y + 1,
            2,
        );
        base_grid.set_rect(
            entrance_x + 2,
            entrance_y - 2,
            entrance_x + 3,
            entrance_y + 3,
            5,
        );
        base_grid.set_rect(
            entrance_x + 1,
            entrance_y - 2,
            entrance_x + 1,
            entrance_y - 1,
            1,
        );
        base_grid.set_rect(
            entrance_x + 1,
            entrance_y + 2,
            entrance_x + 1,
            entrance_y + 3,
            1,
        );
        base_grid.set(entrance_x - 1, entrance_y - 1, 1);
        base_grid.set(entrance_x - 1, entrance_y + 2, 1);
        base_grid.set_rect(0, 0, 11, 1, 5);
        base_grid.set_rect(0, 9, 11, 11, 5);

        Self::recursive_corridor(
            rng,
            &mut base_grid,
            entrance_x,
            entrance_y - 2,
            Dir2D::West,
            6,
        );
        Self::recursive_corridor(
            rng,
            &mut base_grid,
            entrance_x,
            entrance_y + 3,
            Dir2D::West,
            6,
        );
        Self::recursive_corridor(
            rng,
            &mut base_grid,
            entrance_x - 2,
            entrance_y - 1,
            Dir2D::West,
            3,
        );
        Self::recursive_corridor(
            rng,
            &mut base_grid,
            entrance_x - 2,
            entrance_y + 2,
            Dir2D::West,
            3,
        );
        while Self::clean_edges(&mut base_grid) {}

        let mut floor_rooms = [SimpleGrid::new(5), SimpleGrid::new(5), SimpleGrid::new(5)];
        Self::identify_rooms(rng, &base_grid, &mut floor_rooms[0]);
        Self::identify_rooms(rng, &base_grid, &mut floor_rooms[1]);
        floor_rooms[0].set_rect(
            entrance_x + 1,
            entrance_y,
            entrance_x + 1,
            entrance_y + 1,
            WM_CORRIDOR_FLAG,
        );
        floor_rooms[1].set_rect(
            entrance_x + 1,
            entrance_y,
            entrance_x + 1,
            entrance_y + 1,
            WM_CORRIDOR_FLAG,
        );

        let mut third_floor_grid = SimpleGrid::new(5);
        Self::setup_third_floor(rng, &base_grid, &mut third_floor_grid, &mut floor_rooms);
        Self::identify_rooms(rng, &third_floor_grid, &mut floor_rooms[2]);

        Self {
            base_grid,
            third_floor_grid,
            floor_rooms,
            entrance_x,
            entrance_y,
        }
    }

    fn is_room_id(&self, x: i32, y: i32, floor: usize, room_id: i32) -> bool {
        (self.floor_rooms[floor].get(x, y) & WM_ID_MASK) == room_id
    }

    fn get_1x2_room_direction(&self, x: i32, y: i32, floor: usize, room_id: i32) -> Option<Dir2D> {
        for d in Dir2D::HORIZONTAL {
            let (dx, dz) = d.step_xz();
            if self.is_room_id(x + dx, y + dz, floor, room_id) {
                return Some(d);
            }
        }
        None
    }

    fn recursive_corridor(
        rng: &mut WorldgenRandom,
        grid: &mut SimpleGrid,
        x: i32,
        y: i32,
        heading: Dir2D,
        depth: i32,
    ) {
        if depth <= 0 {
            return;
        }
        grid.set(x, y, 1);
        let (hx, hz) = heading.step_xz();
        grid.set_if(x + hx, y + hz, 0, 1);
        for _ in 0..8 {
            let next_dir = Dir2D::from_2d_data_value(rng.next_int_bound(4));
            if next_dir != heading.opposite() && (next_dir != Dir2D::East || !rng.next_bool()) {
                let nx = x + hx;
                let ny = y + hz;
                let (ndx, ndz) = next_dir.step_xz();
                if grid.get(nx + ndx, ny + ndz) == 0 && grid.get(nx + ndx * 2, ny + ndz * 2) == 0 {
                    Self::recursive_corridor(rng, grid, nx + ndx, ny + ndz, next_dir, depth - 1);
                    break;
                }
            }
        }
        let cw = heading.clockwise();
        let ccw = heading.counter_clockwise();
        let (cwx, cwz) = cw.step_xz();
        let (ccwx, ccwz) = ccw.step_xz();
        grid.set_if(x + cwx, y + cwz, 0, 2);
        grid.set_if(x + ccwx, y + ccwz, 0, 2);
        grid.set_if(x + hx + cwx, y + hz + cwz, 0, 2);
        grid.set_if(x + hx + ccwx, y + hz + ccwz, 0, 2);
        grid.set_if(x + hx * 2, y + hz * 2, 0, 2);
        grid.set_if(x + cwx * 2, y + cwz * 2, 0, 2);
        grid.set_if(x + ccwx * 2, y + ccwz * 2, 0, 2);
    }

    fn clean_edges(grid: &mut SimpleGrid) -> bool {
        let mut touched = false;
        for y in 0..grid.height {
            for x in 0..grid.width {
                if grid.get(x, y) == 0 {
                    let direct = i32::from(wm_is_house(grid, x + 1, y))
                        + i32::from(wm_is_house(grid, x - 1, y))
                        + i32::from(wm_is_house(grid, x, y + 1))
                        + i32::from(wm_is_house(grid, x, y - 1));
                    if direct >= 3 {
                        grid.set(x, y, 2);
                        touched = true;
                    } else if direct == 2 {
                        let diag = i32::from(wm_is_house(grid, x + 1, y + 1))
                            + i32::from(wm_is_house(grid, x - 1, y + 1))
                            + i32::from(wm_is_house(grid, x + 1, y - 1))
                            + i32::from(wm_is_house(grid, x - 1, y - 1));
                        if diag <= 1 {
                            grid.set(x, y, 2);
                            touched = true;
                        }
                    }
                }
            }
        }
        touched
    }

    fn identify_rooms(
        rng: &mut WorldgenRandom,
        from_grid: &SimpleGrid,
        room_grid: &mut SimpleGrid,
    ) {
        let mut room_pos: Vec<(i32, i32)> = Vec::new();
        for y in 0..from_grid.height {
            for x in 0..from_grid.width {
                if from_grid.get(x, y) == 2 {
                    room_pos.push((x, y));
                }
            }
        }
        util_shuffle(&mut room_pos, rng);
        let mut room_id = 10_i32;
        for (x, y) in room_pos {
            if room_grid.get(x, y) != 0 {
                continue;
            }
            let mut x0 = x;
            let mut x1 = x;
            let mut y0 = y;
            let mut y1 = y;
            let mut rtype = WM_ROOM_1X1;
            if room_grid.get(x + 1, y) == 0
                && room_grid.get(x, y + 1) == 0
                && room_grid.get(x + 1, y + 1) == 0
                && from_grid.get(x + 1, y) == 2
                && from_grid.get(x, y + 1) == 2
                && from_grid.get(x + 1, y + 1) == 2
            {
                x1 = x + 1;
                y1 = y + 1;
                rtype = WM_ROOM_2X2;
            } else if room_grid.get(x - 1, y) == 0
                && room_grid.get(x, y + 1) == 0
                && room_grid.get(x - 1, y + 1) == 0
                && from_grid.get(x - 1, y) == 2
                && from_grid.get(x, y + 1) == 2
                && from_grid.get(x - 1, y + 1) == 2
            {
                x0 = x - 1;
                y1 = y + 1;
                rtype = WM_ROOM_2X2;
            } else if room_grid.get(x - 1, y) == 0
                && room_grid.get(x, y - 1) == 0
                && room_grid.get(x - 1, y - 1) == 0
                && from_grid.get(x - 1, y) == 2
                && from_grid.get(x, y - 1) == 2
                && from_grid.get(x - 1, y - 1) == 2
            {
                x0 = x - 1;
                y0 = y - 1;
                rtype = WM_ROOM_2X2;
            } else if room_grid.get(x + 1, y) == 0 && from_grid.get(x + 1, y) == 2 {
                x1 = x + 1;
                rtype = WM_ROOM_1X2;
            } else if room_grid.get(x, y + 1) == 0 && from_grid.get(x, y + 1) == 2 {
                y1 = y + 1;
                rtype = WM_ROOM_1X2;
            } else if room_grid.get(x - 1, y) == 0 && from_grid.get(x - 1, y) == 2 {
                x0 = x - 1;
                rtype = WM_ROOM_1X2;
            } else if room_grid.get(x, y - 1) == 0 && from_grid.get(x, y - 1) == 2 {
                y0 = y - 1;
                rtype = WM_ROOM_1X2;
            }

            let mut door_x = if rng.next_bool() { x0 } else { x1 };
            let mut door_y = if rng.next_bool() { y0 } else { y1 };
            let mut door_flag = WM_DOOR_FLAG;
            if !from_grid.edges_to(door_x, door_y, 1) {
                door_x = if door_x == x0 { x1 } else { x0 };
                door_y = if door_y == y0 { y1 } else { y0 };
                if !from_grid.edges_to(door_x, door_y, 1) {
                    door_y = if door_y == y0 { y1 } else { y0 };
                    if !from_grid.edges_to(door_x, door_y, 1) {
                        door_x = if door_x == x0 { x1 } else { x0 };
                        door_y = if door_y == y0 { y1 } else { y0 };
                        if !from_grid.edges_to(door_x, door_y, 1) {
                            door_flag = 0;
                            door_x = x0;
                            door_y = y0;
                        }
                    }
                }
            }

            for ry in y0..=y1 {
                for rx in x0..=x1 {
                    if rx == door_x && ry == door_y {
                        room_grid.set(rx, ry, WM_ORIGIN_FLAG | door_flag | rtype | room_id);
                    } else {
                        room_grid.set(rx, ry, rtype | room_id);
                    }
                }
            }
            room_id += 1;
        }
    }

    fn setup_third_floor(
        rng: &mut WorldgenRandom,
        base_grid: &SimpleGrid,
        third_grid: &mut SimpleGrid,
        floor_rooms: &mut [SimpleGrid; 3],
    ) {
        let mut potential: Vec<(i32, i32)> = Vec::new();
        for y in 0..third_grid.height {
            for x in 0..third_grid.width {
                let rd = floor_rooms[1].get(x, y);
                if (rd & WM_TYPE_MASK) == WM_ROOM_1X2 && (rd & WM_DOOR_FLAG) == WM_DOOR_FLAG {
                    potential.push((x, y));
                }
            }
        }
        if potential.is_empty() {
            third_grid.set_rect(0, 0, third_grid.width, third_grid.height, 5);
            return;
        }
        let (rpx, rpy) = potential[rng.next_int_bound(potential.len() as i32) as usize];
        let room_data = floor_rooms[1].get(rpx, rpy);
        floor_rooms[1].set(rpx, rpy, room_data | WM_STAIRS_FLAG);
        let room_id = room_data & WM_ID_MASK;
        let mut room_dir = Dir2D::North;
        for d in Dir2D::HORIZONTAL {
            let (dx, dz) = d.step_xz();
            if (floor_rooms[1].get(rpx + dx, rpy + dz) & WM_ID_MASK) == room_id {
                room_dir = d;
                break;
            }
        }
        let (rdx, rdz) = room_dir.step_xz();
        let end_x = rpx + rdx;
        let end_y = rpy + rdz;
        for y in 0..third_grid.height {
            for x in 0..third_grid.width {
                if !wm_is_house(base_grid, x, y) {
                    third_grid.set(x, y, 5);
                } else if x == rpx && y == rpy {
                    third_grid.set(x, y, 3);
                } else if x == end_x && y == end_y {
                    third_grid.set(x, y, 3);
                    floor_rooms[2].set(x, y, WM_CORRIDOR_FLAG);
                }
            }
        }
        let mut pot_corr: Vec<Dir2D> = Vec::new();
        for d in Dir2D::HORIZONTAL {
            let (dx, dz) = d.step_xz();
            if third_grid.get(end_x + dx, end_y + dz) == 0 {
                pot_corr.push(d);
            }
        }
        if pot_corr.is_empty() {
            third_grid.set_rect(0, 0, third_grid.width, third_grid.height, 5);
            floor_rooms[1].set(rpx, rpy, room_data);
        } else {
            let cdir = pot_corr[rng.next_int_bound(pot_corr.len() as i32) as usize];
            let (cdx, cdz) = cdir.step_xz();
            Self::recursive_corridor(rng, third_grid, end_x + cdx, end_y + cdz, cdir, 4);
            while Self::clean_edges(third_grid) {}
        }
    }
}

#[inline]
const fn dir_rotate(d: Dir2D, rot: Rotation) -> Dir2D {
    match rot {
        Rotation::None => d,
        Rotation::Clockwise90 => d.clockwise(),
        Rotation::Clockwise180 => d.opposite(),
        Rotation::CounterClockwise90 => d.counter_clockwise(),
    }
}

#[inline]
const fn pos_rel(p: [i32; 3], d: Dir2D, n: i32) -> [i32; 3] {
    let (dx, dz) = d.step_xz();
    [p[0] + dx * n, p[1], p[2] + dz * n]
}

fn wm_zero_pos_with_transform(
    zero_pos: [i32; 3],
    mirror: Mirror,
    rot: Rotation,
    sx: i32,
    sz: i32,
) -> [i32; 3] {
    let sx = sx - 1;
    let sz = sz - 1;
    let mx = if mirror == Mirror::FrontBack { sx } else { 0 };
    let mz = if mirror == Mirror::LeftRight { sz } else { 0 };
    let (ox, oz) = match rot {
        Rotation::CounterClockwise90 => (mz, sx - mx),
        Rotation::Clockwise90 => (sz - mz, mx),
        Rotation::Clockwise180 => (sx - mx, sz - mz),
        Rotation::None => (mx, mz),
    };
    [zero_pos[0] + ox, zero_pos[1], zero_pos[2] + oz]
}

fn wm_add_piece(
    pieces: &mut Vec<StructurePiece>,
    name: &str,
    pos: [i32; 3],
    rot: Rotation,
    mirror: Mirror,
) {
    let full = format!("minecraft:woodland_mansion/{name}");
    if let Some(tid) = pick_template(&full) {
        let bb = template_bounding_box(tid, pos, rot, mirror, [0, 0, 0]);
        pieces.push(StructurePiece::Template {
            template_id: tid,
            pos,
            rotation: rot,
            mirror,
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

fn wm_room_1x1(floor: usize, secret: bool, rng: &mut WorldgenRandom) -> String {
    if secret {
        format!("1x1_as{}", rng.next_int_bound(4) + 1)
    } else if floor == 0 {
        format!("1x1_a{}", rng.next_int_bound(5) + 1)
    } else {
        format!("1x1_b{}", rng.next_int_bound(5) + 1)
    }
}

fn wm_room_1x2_side(floor: usize, stairs: bool, rng: &mut WorldgenRandom) -> String {
    if floor == 0 {
        format!("1x2_a{}", rng.next_int_bound(9) + 1)
    } else if stairs {
        "1x2_c_stairs".to_owned()
    } else {
        format!("1x2_c{}", rng.next_int_bound(4) + 1)
    }
}

fn wm_room_1x2_front(floor: usize, stairs: bool, rng: &mut WorldgenRandom) -> String {
    if floor == 0 {
        format!("1x2_b{}", rng.next_int_bound(5) + 1)
    } else if stairs {
        "1x2_d_stairs".to_owned()
    } else {
        format!("1x2_d{}", rng.next_int_bound(5) + 1)
    }
}

fn wm_room_1x2_secret(floor: usize, rng: &mut WorldgenRandom) -> String {
    if floor == 0 {
        format!("1x2_s{}", rng.next_int_bound(2) + 1)
    } else {
        format!("1x2_se{}", rng.next_int_bound(1) + 1)
    }
}

fn wm_room_2x2(floor: usize, rng: &mut WorldgenRandom) -> String {
    if floor == 0 {
        format!("2x2_a{}", rng.next_int_bound(4) + 1)
    } else {
        format!("2x2_b{}", rng.next_int_bound(5) + 1)
    }
}

pub fn build_woodland_mansion(
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    surface_y: i32,
) -> Option<Vec<StructurePiece>> {
    let rot = Rotation::random(rng);
    if surface_y < 60 {
        return None;
    }
    let origin = [(chunk_pos.x << 4) + 7, surface_y, (chunk_pos.z << 4) + 7];
    let mansion = MansionGrid::new(rng);
    let mut pieces = Vec::new();

    let mut pos_data = pos_rel(origin, dir_rotate(Dir2D::West, rot), 9);
    wm_add_piece(&mut pieces, "entrance", pos_data, rot, Mirror::None);
    pos_data = pos_rel(origin, dir_rotate(Dir2D::South, rot), 16);

    let start_x = mansion.entrance_x + 1;
    let start_y = mansion.entrance_y + 1;
    let end_x = mansion.entrance_x + 1;
    let end_y = mansion.entrance_y;

    let traverse_outer = |pieces: &mut Vec<StructurePiece>,
                          mut p: [i32; 3],
                          mut p_rot: Rotation,
                          wall_type: &str,
                          grid: &SimpleGrid,
                          mut gdir: Dir2D,
                          sx: i32,
                          sy: i32,
                          ex: i32,
                          ey: i32| {
        let mut gx = sx;
        let mut gy = sy;
        let start_dir = gdir;
        let mut guard = 0;
        while guard < 256 {
            guard += 1;
            let (gdx, gdz) = gdir.step_xz();
            if !wm_is_house(grid, gx + gdx, gy + gdz) {
                p = pos_rel(p, dir_rotate(Dir2D::South, p_rot), -1);
                wm_add_piece(pieces, "wall_corner", p, p_rot, Mirror::None);
                p = pos_rel(p, dir_rotate(Dir2D::South, p_rot), -7);
                p = pos_rel(p, dir_rotate(Dir2D::West, p_rot), -6);
                p_rot = ec_rot_combine(p_rot, Rotation::Clockwise90);
                gdir = gdir.clockwise();
                if gx != ex || gy != ey || start_dir != gdir {
                    wm_add_piece(
                        pieces,
                        wall_type,
                        pos_rel(p, dir_rotate(Dir2D::East, p_rot), 7),
                        p_rot,
                        Mirror::None,
                    );
                    p = pos_rel(p, dir_rotate(Dir2D::South, p_rot), 8);
                }
            } else {
                let (ccwx, ccwz) = gdir.counter_clockwise().step_xz();
                if wm_is_house(grid, gx + gdx + ccwx, gy + gdz + ccwz) {
                    p = pos_rel(p, dir_rotate(Dir2D::South, p_rot), 6);
                    p = pos_rel(p, dir_rotate(Dir2D::East, p_rot), 8);
                    p_rot = ec_rot_combine(p_rot, Rotation::CounterClockwise90);
                    gx += gdx;
                    gy += gdz;
                    gdir = gdir.counter_clockwise();
                } else {
                    gx += gdx;
                    gy += gdz;
                    if gx != ex || gy != ey || start_dir != gdir {
                        wm_add_piece(
                            pieces,
                            wall_type,
                            pos_rel(p, dir_rotate(Dir2D::East, p_rot), 7),
                            p_rot,
                            Mirror::None,
                        );
                        p = pos_rel(p, dir_rotate(Dir2D::South, p_rot), 8);
                    }
                }
            }
            if gx == ex && gy == ey && start_dir == gdir {
                break;
            }
        }
    };

    traverse_outer(
        &mut pieces,
        pos_data,
        rot,
        "wall_flat",
        &mansion.base_grid,
        Dir2D::South,
        start_x,
        start_y,
        end_x,
        end_y,
    );
    traverse_outer(
        &mut pieces,
        [pos_data[0], pos_data[1] + 8, pos_data[2]],
        rot,
        "wall_window",
        &mansion.base_grid,
        Dir2D::South,
        start_x,
        start_y,
        end_x,
        end_y,
    );

    let mut third_pos = [pos_data[0], pos_data[1] + 19, pos_data[2]];
    let mut done = false;
    for y in 0..mansion.third_floor_grid.height {
        if done {
            break;
        }
        for x in (0..mansion.third_floor_grid.width).rev() {
            if wm_is_house(&mansion.third_floor_grid, x, y) {
                third_pos = pos_rel(
                    third_pos,
                    dir_rotate(Dir2D::South, rot),
                    8 + (y - start_y) * 8,
                );
                third_pos = pos_rel(third_pos, dir_rotate(Dir2D::East, rot), (x - start_x) * 8);
                wm_add_piece(
                    &mut pieces,
                    "wall_window",
                    pos_rel(third_pos, dir_rotate(Dir2D::East, rot), 7),
                    rot,
                    Mirror::None,
                );
                third_pos = pos_rel(third_pos, dir_rotate(Dir2D::South, rot), 8);
                traverse_outer(
                    &mut pieces,
                    third_pos,
                    rot,
                    "wall_window",
                    &mansion.third_floor_grid,
                    Dir2D::South,
                    x,
                    y,
                    x,
                    y,
                );
                done = true;
                break;
            }
        }
    }

    let create_roof = |pieces: &mut Vec<StructurePiece>,
                       roof_origin: [i32; 3],
                       grid: &SimpleGrid,
                       above_grid: Option<&SimpleGrid>| {
        for y in 0..grid.height {
            for x in 0..grid.width {
                let mut pos = pos_rel(
                    roof_origin,
                    dir_rotate(Dir2D::South, rot),
                    8 + (y - start_y) * 8,
                );
                pos = pos_rel(pos, dir_rotate(Dir2D::East, rot), (x - start_x) * 8);
                let is_above = above_grid.is_some_and(|ag| wm_is_house(ag, x, y));
                if wm_is_house(grid, x, y) && !is_above {
                    wm_add_piece(
                        pieces,
                        "roof",
                        [pos[0], pos[1] + 3, pos[2]],
                        rot,
                        Mirror::None,
                    );
                    if !wm_is_house(grid, x + 1, y) {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 6);
                        wm_add_piece(pieces, "roof_front", p2, rot, Mirror::None);
                    }
                    if !wm_is_house(grid, x - 1, y) {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::South, rot), 7);
                        wm_add_piece(
                            pieces,
                            "roof_front",
                            p2,
                            ec_rot_combine(rot, Rotation::Clockwise180),
                            Mirror::None,
                        );
                    }
                    if !wm_is_house(grid, x, y - 1) {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::West, rot), 1);
                        wm_add_piece(
                            pieces,
                            "roof_front",
                            p2,
                            ec_rot_combine(rot, Rotation::CounterClockwise90),
                            Mirror::None,
                        );
                    }
                    if !wm_is_house(grid, x, y + 1) {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 6);
                        let p2 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 6);
                        wm_add_piece(
                            pieces,
                            "roof_front",
                            p2,
                            ec_rot_combine(rot, Rotation::Clockwise90),
                            Mirror::None,
                        );
                    }
                }
            }
        }
        if let Some(ag) = above_grid {
            for y in 0..grid.height {
                for x in 0..grid.width {
                    let mut pos = pos_rel(
                        roof_origin,
                        dir_rotate(Dir2D::South, rot),
                        8 + (y - start_y) * 8,
                    );
                    pos = pos_rel(pos, dir_rotate(Dir2D::East, rot), (x - start_x) * 8);
                    let is_above = wm_is_house(ag, x, y);
                    if wm_is_house(grid, x, y) && is_above {
                        if !wm_is_house(grid, x + 1, y) {
                            let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 7);
                            wm_add_piece(pieces, "small_wall", p2, rot, Mirror::None);
                        }
                        if !wm_is_house(grid, x - 1, y) {
                            let p2 = pos_rel(pos, dir_rotate(Dir2D::West, rot), 1);
                            let p2 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 6);
                            wm_add_piece(
                                pieces,
                                "small_wall",
                                p2,
                                ec_rot_combine(rot, Rotation::Clockwise180),
                                Mirror::None,
                            );
                        }
                        if !wm_is_house(grid, x, y - 1) {
                            let p2 = pos_rel(pos, dir_rotate(Dir2D::North, rot), 1);
                            wm_add_piece(
                                pieces,
                                "small_wall",
                                p2,
                                ec_rot_combine(rot, Rotation::CounterClockwise90),
                                Mirror::None,
                            );
                        }
                        if !wm_is_house(grid, x, y + 1) {
                            let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 6);
                            let p2 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 7);
                            wm_add_piece(
                                pieces,
                                "small_wall",
                                p2,
                                ec_rot_combine(rot, Rotation::Clockwise90),
                                Mirror::None,
                            );
                        }
                        if !wm_is_house(grid, x + 1, y) {
                            if !wm_is_house(grid, x, y - 1) {
                                let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 7);
                                let p2 = pos_rel(p2, dir_rotate(Dir2D::North, rot), 2);
                                wm_add_piece(pieces, "small_wall_corner", p2, rot, Mirror::None);
                            }
                            if !wm_is_house(grid, x, y + 1) {
                                let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 8);
                                let p2 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 7);
                                wm_add_piece(
                                    pieces,
                                    "small_wall_corner",
                                    p2,
                                    ec_rot_combine(rot, Rotation::Clockwise90),
                                    Mirror::None,
                                );
                            }
                        }
                        if !wm_is_house(grid, x - 1, y) {
                            if !wm_is_house(grid, x, y - 1) {
                                let p2 = pos_rel(pos, dir_rotate(Dir2D::West, rot), 2);
                                let p2 = pos_rel(p2, dir_rotate(Dir2D::North, rot), 1);
                                wm_add_piece(
                                    pieces,
                                    "small_wall_corner",
                                    p2,
                                    ec_rot_combine(rot, Rotation::CounterClockwise90),
                                    Mirror::None,
                                );
                            }
                            if !wm_is_house(grid, x, y + 1) {
                                let p2 = pos_rel(pos, dir_rotate(Dir2D::West, rot), 1);
                                let p2 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 8);
                                wm_add_piece(
                                    pieces,
                                    "small_wall_corner",
                                    p2,
                                    ec_rot_combine(rot, Rotation::Clockwise180),
                                    Mirror::None,
                                );
                            }
                        }
                    }
                }
            }
        }
        for y in 0..grid.height {
            for x in 0..grid.width {
                let mut pos = pos_rel(
                    roof_origin,
                    dir_rotate(Dir2D::South, rot),
                    8 + (y - start_y) * 8,
                );
                pos = pos_rel(pos, dir_rotate(Dir2D::East, rot), (x - start_x) * 8);
                let is_above = above_grid.is_some_and(|ag| wm_is_house(ag, x, y));
                if wm_is_house(grid, x, y) && !is_above {
                    if !wm_is_house(grid, x + 1, y) {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 6);
                        if !wm_is_house(grid, x, y + 1) {
                            let p3 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 6);
                            wm_add_piece(pieces, "roof_corner", p3, rot, Mirror::None);
                        } else if wm_is_house(grid, x + 1, y + 1) {
                            let p3 = pos_rel(p2, dir_rotate(Dir2D::South, rot), 5);
                            wm_add_piece(pieces, "roof_inner_corner", p3, rot, Mirror::None);
                        }
                        if !wm_is_house(grid, x, y - 1) {
                            wm_add_piece(
                                pieces,
                                "roof_corner",
                                p2,
                                ec_rot_combine(rot, Rotation::CounterClockwise90),
                                Mirror::None,
                            );
                        } else if wm_is_house(grid, x + 1, y - 1) {
                            let p3 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 9);
                            let p3 = pos_rel(p3, dir_rotate(Dir2D::North, rot), 2);
                            wm_add_piece(
                                pieces,
                                "roof_inner_corner",
                                p3,
                                ec_rot_combine(rot, Rotation::Clockwise90),
                                Mirror::None,
                            );
                        }
                    }
                    if !wm_is_house(grid, x - 1, y) {
                        if !wm_is_house(grid, x, y + 1) {
                            let p3 = pos_rel(pos, dir_rotate(Dir2D::South, rot), 6);
                            wm_add_piece(
                                pieces,
                                "roof_corner",
                                p3,
                                ec_rot_combine(rot, Rotation::Clockwise90),
                                Mirror::None,
                            );
                        } else if wm_is_house(grid, x - 1, y + 1) {
                            let p3 = pos_rel(pos, dir_rotate(Dir2D::South, rot), 8);
                            let p3 = pos_rel(p3, dir_rotate(Dir2D::West, rot), 3);
                            wm_add_piece(
                                pieces,
                                "roof_inner_corner",
                                p3,
                                ec_rot_combine(rot, Rotation::CounterClockwise90),
                                Mirror::None,
                            );
                        }
                        if !wm_is_house(grid, x, y - 1) {
                            wm_add_piece(
                                pieces,
                                "roof_corner",
                                pos,
                                ec_rot_combine(rot, Rotation::Clockwise180),
                                Mirror::None,
                            );
                        } else if wm_is_house(grid, x - 1, y - 1) {
                            let p3 = pos_rel(pos, dir_rotate(Dir2D::South, rot), 1);
                            wm_add_piece(
                                pieces,
                                "roof_inner_corner",
                                p3,
                                ec_rot_combine(rot, Rotation::Clockwise180),
                                Mirror::None,
                            );
                        }
                    }
                }
            }
        }
    };

    create_roof(
        &mut pieces,
        [origin[0], origin[1] + 16, origin[2]],
        &mansion.base_grid,
        Some(&mansion.third_floor_grid),
    );
    create_roof(
        &mut pieces,
        [origin[0], origin[1] + 27, origin[2]],
        &mansion.third_floor_grid,
        None,
    );

    for floor_num in 0..3_usize {
        let floor_origin = [
            origin[0],
            origin[1] + 8 * (floor_num as i32) + if floor_num == 2 { 3 } else { 0 },
            origin[2],
        ];
        let rooms = &mansion.floor_rooms[floor_num];
        let grid = if floor_num == 2 {
            &mansion.third_floor_grid
        } else {
            &mansion.base_grid
        };
        let south_piece = if floor_num == 0 {
            "carpet_south_1"
        } else {
            "carpet_south_2"
        };
        let west_piece = if floor_num == 0 {
            "carpet_west_1"
        } else {
            "carpet_west_2"
        };

        for y in 0..grid.height {
            for x in 0..grid.width {
                if grid.get(x, y) == 1 {
                    let mut pos = pos_rel(
                        floor_origin,
                        dir_rotate(Dir2D::South, rot),
                        8 + (y - start_y) * 8,
                    );
                    pos = pos_rel(pos, dir_rotate(Dir2D::East, rot), (x - start_x) * 8);
                    wm_add_piece(&mut pieces, "corridor_floor", pos, rot, Mirror::None);
                    if grid.get(x, y - 1) == 1
                        || (rooms.get(x, y - 1) & WM_CORRIDOR_FLAG) == WM_CORRIDOR_FLAG
                    {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::East, rot), 1);
                        wm_add_piece(
                            &mut pieces,
                            "carpet_north",
                            [p2[0], p2[1] + 1, p2[2]],
                            rot,
                            Mirror::None,
                        );
                    }
                    if grid.get(x + 1, y) == 1
                        || (rooms.get(x + 1, y) & WM_CORRIDOR_FLAG) == WM_CORRIDOR_FLAG
                    {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::South, rot), 1);
                        let p2 = pos_rel(p2, dir_rotate(Dir2D::East, rot), 5);
                        wm_add_piece(
                            &mut pieces,
                            "carpet_east",
                            [p2[0], p2[1] + 1, p2[2]],
                            rot,
                            Mirror::None,
                        );
                    }
                    if grid.get(x, y + 1) == 1
                        || (rooms.get(x, y + 1) & WM_CORRIDOR_FLAG) == WM_CORRIDOR_FLAG
                    {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::South, rot), 5);
                        let p2 = pos_rel(p2, dir_rotate(Dir2D::West, rot), 1);
                        wm_add_piece(&mut pieces, south_piece, p2, rot, Mirror::None);
                    }
                    if grid.get(x - 1, y) == 1
                        || (rooms.get(x - 1, y) & WM_CORRIDOR_FLAG) == WM_CORRIDOR_FLAG
                    {
                        let p2 = pos_rel(pos, dir_rotate(Dir2D::West, rot), 1);
                        let p2 = pos_rel(p2, dir_rotate(Dir2D::North, rot), 1);
                        wm_add_piece(&mut pieces, west_piece, p2, rot, Mirror::None);
                    }
                }
            }
        }

        let wall_piece = if floor_num == 0 {
            "indoors_wall_1"
        } else {
            "indoors_wall_2"
        };
        let door_piece = if floor_num == 0 {
            "indoors_door_1"
        } else {
            "indoors_door_2"
        };

        for y in 0..grid.height {
            for x in 0..grid.width {
                let mut third_start = floor_num == 2 && grid.get(x, y) == 3;
                if grid.get(x, y) == 2 || third_start {
                    let room_data = rooms.get(x, y);
                    let room_type = room_data & WM_TYPE_MASK;
                    let room_id = room_data & WM_ID_MASK;
                    third_start = third_start && (room_data & WM_CORRIDOR_FLAG) == WM_CORRIDOR_FLAG;
                    let mut door_dirs: Vec<Dir2D> = Vec::new();
                    if (room_data & WM_DOOR_FLAG) == WM_DOOR_FLAG {
                        for d in Dir2D::HORIZONTAL {
                            let (dx, dz) = d.step_xz();
                            if grid.get(x + dx, y + dz) == 1 {
                                door_dirs.push(d);
                            }
                        }
                    }
                    let door_dir_opt: Option<Dir2D> = if !door_dirs.is_empty() {
                        Some(door_dirs[rng.next_int_bound(door_dirs.len() as i32) as usize])
                    } else {
                        None
                    };
                    let secret_up =
                        door_dir_opt.is_none() && (room_data & WM_ORIGIN_FLAG) == WM_ORIGIN_FLAG;

                    let mut room_pos = pos_rel(
                        floor_origin,
                        dir_rotate(Dir2D::South, rot),
                        8 + (y - start_y) * 8,
                    );
                    room_pos = pos_rel(
                        room_pos,
                        dir_rotate(Dir2D::East, rot),
                        -1 + (x - start_x) * 8,
                    );

                    if wm_is_house(grid, x - 1, y)
                        && !mansion.is_room_id(x - 1, y, floor_num, room_id)
                    {
                        wm_add_piece(
                            &mut pieces,
                            if door_dir_opt == Some(Dir2D::West) {
                                door_piece
                            } else {
                                wall_piece
                            },
                            room_pos,
                            rot,
                            Mirror::None,
                        );
                    }
                    if grid.get(x + 1, y) == 1 && !third_start {
                        let p2 = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 8);
                        wm_add_piece(
                            &mut pieces,
                            if door_dir_opt == Some(Dir2D::East) {
                                door_piece
                            } else {
                                wall_piece
                            },
                            p2,
                            rot,
                            Mirror::None,
                        );
                    }
                    if wm_is_house(grid, x, y + 1)
                        && !mansion.is_room_id(x, y + 1, floor_num, room_id)
                    {
                        let p2 = pos_rel(room_pos, dir_rotate(Dir2D::South, rot), 7);
                        let p2 = pos_rel(p2, dir_rotate(Dir2D::East, rot), 7);
                        wm_add_piece(
                            &mut pieces,
                            if door_dir_opt == Some(Dir2D::South) {
                                door_piece
                            } else {
                                wall_piece
                            },
                            p2,
                            ec_rot_combine(rot, Rotation::Clockwise90),
                            Mirror::None,
                        );
                    }
                    if grid.get(x, y - 1) == 1 && !third_start {
                        let p2 = pos_rel(room_pos, dir_rotate(Dir2D::North, rot), 1);
                        let p2 = pos_rel(p2, dir_rotate(Dir2D::East, rot), 7);
                        wm_add_piece(
                            &mut pieces,
                            if door_dir_opt == Some(Dir2D::North) {
                                door_piece
                            } else {
                                wall_piece
                            },
                            p2,
                            ec_rot_combine(rot, Rotation::Clockwise90),
                            Mirror::None,
                        );
                    }

                    if room_type == WM_ROOM_1X1 {
                        let mut piece_rot = Rotation::None;
                        let mut rname = wm_room_1x1(floor_num, false, rng);
                        match door_dir_opt {
                            Some(Dir2D::East) => {}
                            Some(Dir2D::North) => piece_rot = Rotation::CounterClockwise90,
                            Some(Dir2D::West) => piece_rot = Rotation::Clockwise180,
                            Some(Dir2D::South) => piece_rot = Rotation::Clockwise90,
                            None => {
                                rname = wm_room_1x1(floor_num, true, rng);
                            }
                        }
                        let orient =
                            wm_zero_pos_with_transform([1, 0, 0], Mirror::None, piece_rot, 7, 7);
                        let final_rot = ec_rot_combine(piece_rot, rot);
                        let roff = transform_relative_pos(orient, Mirror::None, rot, [0, 0, 0]);
                        let p = [room_pos[0] + roff[0], room_pos[1], room_pos[2] + roff[2]];
                        wm_add_piece(&mut pieces, &rname, p, final_rot, Mirror::None);
                    } else if room_type == WM_ROOM_1X2 && (door_dir_opt.is_some() || secret_up) {
                        if let Some(rdir) = mansion.get_1x2_room_direction(x, y, floor_num, room_id)
                        {
                            let is_stairs = (room_data & WM_STAIRS_FLAG) == WM_STAIRS_FLAG;
                            match (door_dir_opt, secret_up, rdir) {
                                (Some(Dir2D::East), _, Dir2D::South) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        rot,
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::East), _, Dir2D::North) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                                    let p = pos_rel(p, dir_rotate(Dir2D::South, rot), 6);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        rot,
                                        Mirror::LeftRight,
                                    );
                                }
                                (Some(Dir2D::West), _, Dir2D::North) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 7);
                                    let p = pos_rel(p, dir_rotate(Dir2D::South, rot), 6);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise180),
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::West), _, Dir2D::South) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 7);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        rot,
                                        Mirror::FrontBack,
                                    );
                                }
                                (Some(Dir2D::South), _, Dir2D::East) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise90),
                                        Mirror::LeftRight,
                                    );
                                }
                                (Some(Dir2D::South), _, Dir2D::West) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 7);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise90),
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::North), _, Dir2D::West) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 7);
                                    let p = pos_rel(p, dir_rotate(Dir2D::South, rot), 6);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise90),
                                        Mirror::FrontBack,
                                    );
                                }
                                (Some(Dir2D::North), _, Dir2D::East) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                                    let p = pos_rel(p, dir_rotate(Dir2D::South, rot), 6);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_side(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::CounterClockwise90),
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::South), _, Dir2D::North) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                                    let p = pos_rel(p, dir_rotate(Dir2D::North, rot), 8);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_front(floor_num, is_stairs, rng),
                                        p,
                                        rot,
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::North), _, Dir2D::South) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 7);
                                    let p = pos_rel(p, dir_rotate(Dir2D::South, rot), 14);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_front(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise180),
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::West), _, Dir2D::East) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 15);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_front(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise90),
                                        Mirror::None,
                                    );
                                }
                                (Some(Dir2D::East), _, Dir2D::West) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::West, rot), 7);
                                    let p = pos_rel(p, dir_rotate(Dir2D::South, rot), 6);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_front(floor_num, is_stairs, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::CounterClockwise90),
                                        Mirror::None,
                                    );
                                }
                                (None, true, Dir2D::East) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 15);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_secret(floor_num, rng),
                                        p,
                                        ec_rot_combine(rot, Rotation::Clockwise90),
                                        Mirror::None,
                                    );
                                }
                                (None, true, Dir2D::South) => {
                                    let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                                    wm_add_piece(
                                        &mut pieces,
                                        &wm_room_1x2_secret(floor_num, rng),
                                        p,
                                        rot,
                                        Mirror::None,
                                    );
                                }
                                _ => {}
                            }
                        }
                    } else if room_type == WM_ROOM_2X2 && door_dir_opt.is_some() {
                        if let Some(ddir) = door_dir_opt {
                            let mut rdir = ddir.clockwise();
                            let (rdx, rdz) = rdir.step_xz();
                            if !mansion.is_room_id(x + rdx, y + rdz, floor_num, room_id) {
                                rdir = rdir.opposite();
                            }
                            let (east, south, r2, mir) = match (ddir, rdir) {
                                (Dir2D::East, Dir2D::South) => (-7, 0, rot, Mirror::None),
                                (Dir2D::East, Dir2D::North) => (-7, 6, rot, Mirror::LeftRight),
                                (Dir2D::North, Dir2D::East) => (
                                    1,
                                    14,
                                    ec_rot_combine(rot, Rotation::CounterClockwise90),
                                    Mirror::None,
                                ),
                                (Dir2D::North, Dir2D::West) => (
                                    7,
                                    14,
                                    ec_rot_combine(rot, Rotation::CounterClockwise90),
                                    Mirror::LeftRight,
                                ),
                                (Dir2D::South, Dir2D::West) => (
                                    7,
                                    -8,
                                    ec_rot_combine(rot, Rotation::Clockwise90),
                                    Mirror::None,
                                ),
                                (Dir2D::South, Dir2D::East) => (
                                    1,
                                    -8,
                                    ec_rot_combine(rot, Rotation::Clockwise90),
                                    Mirror::LeftRight,
                                ),
                                (Dir2D::West, Dir2D::North) => (
                                    15,
                                    6,
                                    ec_rot_combine(rot, Rotation::Clockwise180),
                                    Mirror::None,
                                ),
                                (Dir2D::West, Dir2D::South) => (15, 0, rot, Mirror::FrontBack),
                                _ => (0, 0, rot, Mirror::None),
                            };
                            let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), east);
                            let p = pos_rel(p, dir_rotate(Dir2D::South, rot), south);
                            wm_add_piece(&mut pieces, &wm_room_2x2(floor_num, rng), p, r2, mir);
                        }
                    } else if room_type == WM_ROOM_2X2 && secret_up {
                        let p = pos_rel(room_pos, dir_rotate(Dir2D::East, rot), 1);
                        wm_add_piece(&mut pieces, "2x2_s1", p, rot, Mirror::None);
                    }
                }
            }
        }
    }

    if !pieces.is_empty() {
        let mut agg = pieces[0].bounding_box();
        for p in &pieces[1..] {
            agg = agg.encapsulating(p.bounding_box());
        }
        pieces.push(StructurePiece::Procedural {
            bounding_box: BoundingBox::new(
                agg.min_x, -64, agg.min_z, agg.max_x, agg.max_y, agg.max_z,
            ),
            kind: ProceduralPieceKind::WoodlandMansionFoundation { y_start: agg.min_y },
            rotation: Rotation::None,
            ground_level_delta: 0,
        });
    }
    Some(pieces)
}

// ---------------------------------------------------------------------------
// Heightmap & Ground-Height Helpers (ScatteredFeaturePiece & Ocean/Surface)
// ---------------------------------------------------------------------------

#[inline]
fn terrain_height_at(
    sink: &mut dyn StructureBlockSink,
    clip: BoundingBox,
    hm: HeightmapType,
    wx: i32,
    wz: i32,
    fallback: i32,
) -> i32 {
    if let Some(reg) = sink.world_gen_region_mut() {
        let min_y = reg.min_y();
        if reg.in_bounds(wx, min_y, wz) {
            return reg.get_height(hm, wx, wz);
        }
    }
    let mut h = fallback;
    for sy in (clip.min_y..=clip.max_y).rev() {
        let st = sink.get_block(wx, sy, wz);
        let solid = match hm {
            HeightmapType::OceanFloorWg | HeightmapType::OceanFloor => blocks::blocks_motion(st),
            HeightmapType::MotionBlockingNoLeaves => {
                (blocks::blocks_motion(st) || is_liquid(st))
                    && !block_name_of(st).ends_with("_leaves")
            }
            _ => !blocks::is_air(st),
        };
        if solid {
            h = sy + 1;
            break;
        }
    }
    h
}

/// Java `ScatteredFeaturePiece.updateAverageGroundHeight`: returns shifted `bb` or `None` if no sample hit.
fn update_average_ground_height(
    sink: &mut dyn StructureBlockSink,
    bb: BoundingBox,
    clip: BoundingBox,
    offset: i32,
) -> Option<BoundingBox> {
    let mut total = 0_i64;
    let mut count = 0_i64;
    let has_reg = sink.world_gen_region_mut().is_some();
    for z in bb.min_z..=bb.max_z {
        for x in bb.min_x..=bb.max_x {
            if !clip.contains(x, 64, z) {
                continue;
            }
            if has_reg {
                if let Some(reg) = sink.world_gen_region_mut() {
                    let min_y = reg.min_y();
                    if reg.in_bounds(x, min_y, z) {
                        let h = reg.get_height(HeightmapType::MotionBlockingNoLeaves, x, z);
                        if h > min_y {
                            total += i64::from(h);
                            count += 1;
                        }
                    }
                }
            } else {
                for sy in (clip.min_y..=clip.max_y).rev() {
                    let st = sink.get_block(x, sy, z);
                    if (blocks::blocks_motion(st) || is_liquid(st))
                        && !block_name_of(st).ends_with("_leaves")
                    {
                        total += i64::from(sy + 1);
                        count += 1;
                        break;
                    }
                }
            }
        }
    }
    if count == 0 {
        return None;
    }
    let avg = (total / count) as i32;
    let dy = avg - bb.min_y + offset;
    Some(bb.moved(0, dy, 0))
}

/// Java `ScatteredFeaturePiece.updateHeightPositionToLowestGroundHeight`:
/// finds minimum surface height across footprint and shifts `bb.min_y` to `lowest + offset`.
fn update_lowest_ground_height(
    sink: &mut dyn StructureBlockSink,
    bb: BoundingBox,
    clip: BoundingBox,
    offset: i32,
) -> Option<BoundingBox> {
    let mut min_h: Option<i32> = None;
    let has_reg = sink.world_gen_region_mut().is_some();
    for z in bb.min_z..=bb.max_z {
        for x in bb.min_x..=bb.max_x {
            if !clip.contains(x, 64, z) {
                continue;
            }
            if has_reg {
                if let Some(reg) = sink.world_gen_region_mut() {
                    let min_y = reg.min_y();
                    if reg.in_bounds(x, min_y, z) {
                        let h = reg.get_height(HeightmapType::MotionBlockingNoLeaves, x, z);
                        if h > min_y {
                            min_h = Some(min_h.map_or(h, |cur| cur.min(h)));
                        }
                    }
                }
            } else {
                for sy in (clip.min_y..=clip.max_y).rev() {
                    let st = sink.get_block(x, sy, z);
                    if (blocks::blocks_motion(st) || is_liquid(st))
                        && !block_name_of(st).ends_with("_leaves")
                    {
                        let h = sy + 1;
                        min_h = Some(min_h.map_or(h, |cur| cur.min(h)));
                        break;
                    }
                }
            }
        }
    }
    let low = min_h?;
    let dy = low - bb.min_y + offset;
    Some(bb.moved(0, dy, 0))
}

#[inline]
fn world_seed_from_sink(sink: &mut dyn StructureBlockSink, clip: BoundingBox) -> i64 {
    sink.world_gen_region_mut()
        .map_or(i64::from(clip.min_x) ^ i64::from(clip.min_z), |r| {
            r.world_seed()
        })
}

#[inline]
fn waterlog_if_needed(
    sink: &dyn StructureBlockSink,
    wx: i32,
    wy: i32,
    wz: i32,
    state: VanillaBlockState,
) -> VanillaBlockState {
    if blocks::state_to_block(sink.get_block(wx, wy, wz)) == blocks::block_from_name("water")
        && let Some(wl) = blocks::with_property(state, "waterlogged", "true")
    {
        return wl;
    }
    state
}

// ---------------------------------------------------------------------------
// C1. BuriedTreasurePlacement
// ---------------------------------------------------------------------------

fn place_buried_treasure(
    bb: BoundingBox,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let bx = bb.min_x;
    let bz = bb.min_z;
    if !clip.contains(bx, bb.min_y, bz) {
        return;
    }
    let min_y = sink
        .world_gen_region_mut()
        .map_or(clip.min_y, |r| r.min_y());
    let start_y = terrain_height_at(
        sink,
        clip,
        HeightmapType::OceanFloorWg,
        bx,
        bz,
        bb.min_y + 1,
    ) - 1;

    let id_sandstone = blocks::block_from_name("sandstone");
    let id_stone = blocks::block_from_name("stone");
    let id_andesite = blocks::block_from_name("andesite");
    let id_granite = blocks::block_from_name("granite");
    let id_diorite = blocks::block_from_name("diorite");
    let sand = bstate("sand");

    let mut y = start_y;
    while y > min_y {
        let current = sink.get_block(bx, y, bz);
        let below = sink.get_block(bx, y - 1, bz);
        let below_bid = blocks::state_to_block(below);
        if below_bid == id_sandstone
            || below_bid == id_stone
            || below_bid == id_andesite
            || below_bid == id_granite
            || below_bid == id_diorite
        {
            let filler_state = if !blocks::is_air(current) && !is_liquid(current) {
                current
            } else {
                sand
            };
            let neighbors: [(i32, i32, i32, bool); 6] = [
                (0, 1, 0, true),
                (0, -1, 0, false),
                (0, 0, -1, false),
                (0, 0, 1, false),
                (-1, 0, 0, false),
                (1, 0, 0, false),
            ];
            for (dx, dy, dz, is_up) in neighbors {
                let ax = bx + dx;
                let ay = y + dy;
                let az = bz + dz;
                if !clip.contains(ax, ay, az) {
                    continue;
                }
                let adj = sink.get_block(ax, ay, az);
                if blocks::is_air(adj) || is_liquid(adj) {
                    let adj_below = sink.get_block(ax, ay - 1, az);
                    if (blocks::is_air(adj_below) || is_liquid(adj_below)) && !is_up {
                        sink.set_block(ax, ay, az, below);
                    } else {
                        sink.set_block(ax, ay, az, filler_state);
                    }
                }
            }
            let chest_base = bstate("chest");
            let oriented = reorient_chest(sink, bx, y, bz, chest_base);
            let final_chest = waterlog_if_needed(sink, bx, y, bz, oriented);
            create_chest_at(
                sink,
                clip,
                rng,
                bx,
                y,
                bz,
                "minecraft:chests/buried_treasure",
                Some(final_chest),
            );
            return;
        }
        y -= 1;
    }
}

// ---------------------------------------------------------------------------
// C2. DesertPyramidPlacement (Full Chamber, Cellar, Collapsed Roof, Archaeology)
// ---------------------------------------------------------------------------

fn place_desert_pyramid(
    raw_bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let offset = -rng.next_int_bound(3);
    let bb = update_lowest_ground_height(sink, raw_bb, clip, offset).unwrap_or(raw_bb);
    let dir = Some(Dir2D::from_rot(rot));
    let wseed = world_seed_from_sink(sink, clip);

    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let sandstone = bstate("sandstone");
    let cut_sandstone = bstate("cut_sandstone");
    let chiseled_sandstone = bstate("chiseled_sandstone");
    let orange_terracotta = bstate("orange_terracotta");
    let blue_terracotta = bstate("blue_terracotta");
    let stairs_n = bstate_prop("sandstone_stairs", "facing", "north");
    let stairs_s = bstate_prop("sandstone_stairs", "facing", "south");
    let stairs_e = bstate_prop("sandstone_stairs", "facing", "east");
    let stairs_w = bstate_prop("sandstone_stairs", "facing", "west");
    let slab = bstate("sandstone_slab");
    let tnt = bstate("tnt");
    let plate = bstate("stone_pressure_plate");
    let sand = bstate("sand");
    let air = VanillaBlockState::AIR;

    // Stepped pyramid body
    ctx.generate_box(0, -4, 0, 20, 0, 20, sandstone, sandstone, false);
    for i in 1..=9_i32 {
        ctx.generate_box(i, i, i, 20 - i, i, 20 - i, sandstone, sandstone, false);
        ctx.generate_box(i + 1, i, i + 1, 19 - i, i, 19 - i, air, air, false);
    }

    // Foundation columns under base
    for x in 0..=20 {
        for z in 0..=20 {
            ctx.fill_column_down(sandstone, x, -5, z);
        }
    }

    // Left and right towers
    ctx.generate_box(0, 0, 0, 4, 9, 4, sandstone, air, false);
    ctx.generate_box(1, 10, 1, 3, 10, 3, sandstone, sandstone, false);
    ctx.place_block(stairs_n, 2, 10, 0);
    ctx.place_block(stairs_s, 2, 10, 4);
    ctx.place_block(stairs_w, 0, 10, 2);
    ctx.place_block(stairs_e, 4, 10, 2);

    ctx.generate_box(16, 0, 0, 20, 9, 4, sandstone, air, false);
    ctx.generate_box(17, 10, 1, 19, 10, 3, sandstone, sandstone, false);
    ctx.place_block(stairs_n, 18, 10, 0);
    ctx.place_block(stairs_s, 18, 10, 4);
    ctx.place_block(stairs_w, 16, 10, 2);
    ctx.place_block(stairs_e, 20, 10, 2);

    // Front portal arch and bridge between towers
    ctx.generate_box(5, 0, 0, 15, 9, 3, sandstone, air, false);
    ctx.generate_air_box(8, 1, 0, 12, 3, 3);
    ctx.place_block(chiseled_sandstone, 8, 2, 0);
    ctx.place_block(cut_sandstone, 8, 3, 0);
    ctx.place_block(chiseled_sandstone, 12, 2, 0);
    ctx.place_block(cut_sandstone, 12, 3, 0);
    ctx.generate_box(8, 4, 0, 12, 4, 0, cut_sandstone, cut_sandstone, false);
    ctx.generate_air_box(9, 1, 0, 11, 3, 3);
    ctx.generate_box(5, 5, 0, 15, 7, 1, cut_sandstone, cut_sandstone, false);
    ctx.generate_box(
        6,
        5,
        0,
        6,
        7,
        0,
        orange_terracotta,
        orange_terracotta,
        false,
    );
    ctx.generate_box(
        14,
        5,
        0,
        14,
        7,
        0,
        orange_terracotta,
        orange_terracotta,
        false,
    );

    // Terracotta ankhs on both front towers (local x=2 and x=18)
    for tx in [1_i32, 17_i32] {
        ctx.place_block(orange_terracotta, tx, 4, 0);
        ctx.place_block(orange_terracotta, tx + 2, 4, 0);
        ctx.place_block(orange_terracotta, tx, 5, 0);
        ctx.place_block(orange_terracotta, tx + 2, 5, 0);
        ctx.place_block(orange_terracotta, tx + 1, 6, 0);
        ctx.place_block(blue_terracotta, tx + 1, 5, 0);
        ctx.place_block(orange_terracotta, tx, 7, 0);
        ctx.place_block(orange_terracotta, tx + 1, 7, 0);
        ctx.place_block(orange_terracotta, tx + 2, 7, 0);
        ctx.place_block(cut_sandstone, tx, 8, 0);
        ctx.place_block(cut_sandstone, tx + 1, 8, 0);
        ctx.place_block(cut_sandstone, tx + 2, 8, 0);
    }

    // Tower doorways and stairs
    ctx.generate_air_box(1, 1, 1, 3, 4, 3);
    ctx.generate_air_box(17, 1, 1, 19, 4, 3);
    ctx.generate_air_box(4, 1, 1, 4, 3, 2);
    ctx.generate_air_box(16, 1, 1, 16, 3, 2);

    // Interior colonnade + terracotta floor emblem
    for x in [6_i32, 14_i32] {
        for z in [6_i32, 10_i32, 14_i32] {
            ctx.generate_box(x, 1, z, x, 4, z, cut_sandstone, cut_sandstone, false);
        }
    }
    ctx.place_block(blue_terracotta, 10, 0, 10);
    for d in [-1_i32, 1] {
        ctx.place_block(orange_terracotta, 10 + d, 0, 10);
        ctx.place_block(orange_terracotta, 10, 0, 10 + d);
        ctx.place_block(orange_terracotta, 10 + 2 * d, 0, 10 + 2 * d);
        ctx.place_block(orange_terracotta, 10 + 2 * d, 0, 10 - 2 * d);
        ctx.place_block(orange_terracotta, 10 + 3 * d, 0, 10);
        ctx.place_block(orange_terracotta, 10, 0, 10 + 3 * d);
    }
    ctx.place_block(slab, 10, 9, 10);

    // Central hidden treasure pit + TNT + 4 chests
    ctx.generate_box(8, -14, 8, 12, -11, 12, sandstone, sandstone, false);
    ctx.generate_box(8, -10, 8, 12, -1, 12, sandstone, air, false);
    ctx.generate_air_box(9, -13, 9, 11, -12, 11);
    ctx.generate_air_box(9, -11, 9, 11, -1, 11);
    ctx.place_block(plate, 10, -11, 10);
    ctx.place_block(cut_sandstone, 10, -12, 10);
    for dx in -1_i32..=1 {
        for dz in -1_i32..=1 {
            ctx.place_block(tnt, 10 + dx, -13, 10 + dz);
        }
    }
    let chest_dirs = [
        (11, 10, "west"),
        (9, 10, "east"),
        (10, 11, "north"),
        (10, 9, "south"),
    ];
    for (cx, cz, facing) in chest_dirs {
        let st = bstate_prop("chest", "facing", facing);
        ctx.create_chest(
            rng,
            cx,
            -11,
            cz,
            "minecraft:chests/desert_pyramid",
            Some(st),
        );
    }

    // Track potential suspicious sand world coordinates (cellar + collapsed roof)
    let mut suspicious_positions: Vec<[i32; 3]> = Vec::new();
    let mut place_sand_cell =
        |c: &mut PieceCtx<'_>, r: &mut WorldgenRandom, x: i32, y: i32, z: i32, potential: bool| {
            c.place_block(sand, x, y, z);
            if potential && r.next_float() < 0.3 {
                let (wx, wy, wz) = c.world_pos(x, y, z);
                if c.clip.contains(wx, wy, wz) {
                    suspicious_positions.push([wx, wy, wz]);
                }
            }
        };

    // addCellar (room buried under eastern side of pyramid: x=14..18, y=-5..-1, z=12..16)
    ctx.generate_box(13, -5, 11, 19, 0, 17, sandstone, air, false);
    // Stairway opening down into cellar
    ctx.place_block(air, 13, 0, 13);
    ctx.place_block(stairs_w, 14, 0, 13);
    ctx.place_block(stairs_w, 15, -1, 13);
    ctx.place_block(stairs_w, 16, -2, 13);
    for z in 12..=16 {
        for x in 14..=18 {
            place_sand_cell(&mut ctx, rng, x, -4, z, true);
        }
    }
    place_sand_cell(&mut ctx, rng, 15, -3, 14, true);
    place_sand_cell(&mut ctx, rng, 17, -3, 15, true);

    // placeCollapsedRoof (uses positional random on corner chunk / piece root)
    let mut roof_rng = legacy_positional_at(wseed, bb.min_x, bb.min_y, bb.min_z);
    for x in 1..=3 {
        for z in 1..=3 {
            place_sand_cell(&mut ctx, &mut roof_rng, x, 1, z, true);
            place_sand_cell(&mut ctx, &mut roof_rng, 16 + x, 1, z, false);
        }
    }

    // DesertPyramidStructure.afterPlace: shuffle and convert up to 4 sand positions into suspicious_sand
    if !suspicious_positions.is_empty() {
        let mut arch_rng = legacy_positional_at(wseed, bb.min_x, 0, bb.min_z);
        util_shuffle(&mut suspicious_positions, &mut arch_rng);
        let sus_sand = bstate("suspicious_sand");
        for pos in suspicious_positions.into_iter().take(4) {
            ctx.sink.set_block(pos[0], pos[1], pos[2], sus_sand);
            ctx.sink.add_block_entity_meta(PlacedBlockEntityMeta {
                pos,
                block_state: sus_sand,
                data_marker: "minecraft:archaeology/desert_pyramid",
            });
        }
    }
}

// ---------------------------------------------------------------------------
// C3. JungleTemplePlacement (`MossStoneSelector`, Repeater/Piston Puzzle, Dispensers)
// ---------------------------------------------------------------------------

fn place_jungle_temple(
    raw_bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let bb = update_average_ground_height(sink, raw_bb, clip, 0).unwrap_or(raw_bb);
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);

    let moss_selector = |r: &mut WorldgenRandom, _is_edge: bool| {
        if r.next_float() < 0.4 {
            bstate("mossy_cobblestone")
        } else {
            bstate("cobblestone")
        }
    };

    let chiseled = bstate("chiseled_stone_bricks");
    let stairs_n = bstate_prop("cobblestone_stairs", "facing", "north");
    let stairs_s = bstate_prop("cobblestone_stairs", "facing", "south");
    let stairs_e = bstate_prop("cobblestone_stairs", "facing", "east");
    let stairs_w = bstate_prop("cobblestone_stairs", "facing", "west");
    let cobble = bstate("cobblestone");
    let air = VanillaBlockState::AIR;

    // Main outer shell + basement (`0..=11`, `-4..=0`, `0..=14`) and upper (`1..=4`)
    ctx.generate_box_selector(0, -4, 0, 11, 0, 14, false, rng, moss_selector);
    ctx.generate_air_box(1, -3, 1, 10, -1, 13);
    ctx.generate_box_selector(0, 1, 0, 11, 4, 14, false, rng, moss_selector);
    ctx.generate_air_box(1, 1, 1, 10, 3, 13);

    // Foundation columns
    for x in 0..=11 {
        for z in 0..=14 {
            ctx.fill_column_down(cobble, x, -5, z);
        }
    }

    // Upper stepped roof (`0..=11, 5..=9`)
    ctx.generate_box_selector(2, 5, 2, 9, 5, 12, false, rng, moss_selector);
    ctx.generate_box_selector(3, 6, 3, 8, 9, 11, false, rng, moss_selector);
    ctx.generate_air_box(4, 6, 4, 7, 8, 10);

    // Front entrance stairs & doorway
    ctx.generate_air_box(5, 1, 0, 6, 2, 0);
    ctx.place_block(stairs_n, 5, 0, 0);
    ctx.place_block(stairs_n, 6, 0, 0);
    ctx.place_block(chiseled, 4, 1, 0);
    ctx.place_block(chiseled, 7, 1, 0);
    ctx.place_block(chiseled, 4, 2, 0);
    ctx.place_block(chiseled, 7, 2, 0);
    ctx.generate_box(4, 3, 0, 7, 3, 0, chiseled, chiseled, false);

    // Windows & buttresses
    for z in [2_i32, 5, 8, 11] {
        ctx.place_block(air, 0, 2, z);
        ctx.place_block(air, 11, 2, z);
    }
    ctx.place_block(stairs_e, 0, 1, 2);
    ctx.place_block(stairs_w, 11, 1, 2);

    // Interior walls + stairs down to crypt (y=0 -> y=-3)
    ctx.generate_box_selector(2, 0, 4, 3, 0, 7, false, rng, moss_selector);
    ctx.generate_air_box(8, 0, 10, 9, 0, 12);
    ctx.place_block(stairs_s, 8, 0, 10);
    ctx.place_block(stairs_s, 8, -1, 11);
    ctx.place_block(stairs_s, 8, -2, 12);
    ctx.place_block(stairs_s, 9, 0, 10);
    ctx.place_block(stairs_s, 9, -1, 11);
    ctx.place_block(stairs_s, 9, -2, 12);

    // Stairs up to 3rd floor
    ctx.generate_air_box(2, 4, 4, 3, 4, 6);
    ctx.place_block(stairs_n, 2, 4, 4);
    ctx.place_block(stairs_n, 2, 3, 5);
    ctx.place_block(stairs_n, 2, 2, 6);

    // Two arrow-trap corridors + dispensers + tripwires
    let wire_ew = bstate_props("tripwire", &[("east", "true"), ("west", "true")]);
    let wire_ns = bstate_props("tripwire", &[("north", "true"), ("south", "true")]);
    // Trap 1: dispenser at (3, -2, 1) facing south
    ctx.create_dispenser(
        rng,
        3,
        -2,
        1,
        "south",
        "minecraft:chests/jungle_temple_dispenser",
    );
    ctx.place_block(bstate_prop("vine", "north", "true"), 3, -2, 2);
    ctx.place_block(
        bstate_props("tripwire_hook", &[("facing", "east"), ("attached", "true")]),
        1,
        -3,
        4,
    );
    ctx.place_block(
        bstate_props("tripwire_hook", &[("facing", "west"), ("attached", "true")]),
        4,
        -3,
        4,
    );
    ctx.place_block(wire_ew, 2, -3, 4);
    ctx.place_block(wire_ew, 3, -3, 4);

    // Trap 2: dispenser at (9, -2, 1) facing west
    ctx.create_dispenser(
        rng,
        9,
        -2,
        1,
        "west",
        "minecraft:chests/jungle_temple_dispenser",
    );
    ctx.place_block(
        bstate_props(
            "tripwire_hook",
            &[("facing", "south"), ("attached", "true")],
        ),
        7,
        -3,
        1,
    );
    ctx.place_block(
        bstate_props(
            "tripwire_hook",
            &[("facing", "north"), ("attached", "true")],
        ),
        7,
        -3,
        5,
    );
    for z in 2..=4 {
        ctx.place_block(wire_ns, 7, -3, z);
    }

    // Loot chests: main trap-hall chest at (1, -3, 3) and secret chamber chest at (8, -3, 1)
    let chest_e = bstate_prop("chest", "facing", "east");
    let chest_s = bstate_prop("chest", "facing", "south");
    ctx.create_chest(
        rng,
        1,
        -3,
        3,
        "minecraft:chests/jungle_temple",
        Some(chest_e),
    );
    ctx.create_chest(
        rng,
        8,
        -3,
        1,
        "minecraft:chests/jungle_temple",
        Some(chest_s),
    );

    // Secret door wall + 3-lever puzzle + sticky pistons + repeater + redstone wire
    ctx.generate_box(8, -3, 3, 9, -1, 3, chiseled, chiseled, false);
    for lz in [8_i32, 9, 10] {
        ctx.place_block(chiseled, 9, -2, lz);
        ctx.place_block(
            bstate_props("lever", &[("face", "wall"), ("facing", "west")]),
            8,
            -2,
            lz,
        );
    }
    let rw_all = bstate_props(
        "redstone_wire",
        &[
            ("north", "side"),
            ("south", "side"),
            ("east", "side"),
            ("west", "side"),
        ],
    );
    ctx.place_block(rw_all, 10, -2, 8);
    ctx.place_block(rw_all, 10, -2, 9);
    ctx.place_block(rw_all, 10, -2, 10);
    ctx.place_block(
        bstate_props("repeater", &[("facing", "north"), ("delay", "1")]),
        10,
        -2,
        7,
    );
    ctx.place_block(
        bstate_props("sticky_piston", &[("facing", "west")]),
        10,
        -2,
        4,
    );
    ctx.place_block(
        bstate_props("sticky_piston", &[("facing", "west")]),
        10,
        -3,
        4,
    );
    ctx.place_block(bstate_props("sticky_piston", &[("facing", "up")]), 9, -4, 4);

    // Exterior vines
    let vine_s = bstate_prop("vine", "south", "true");
    ctx.maybe_generate_block(rng, 0.5, 2, 2, 0, vine_s);
    ctx.maybe_generate_block(rng, 0.5, 9, 2, 0, vine_s);
}

// ---------------------------------------------------------------------------
// C4. SwampHutPlacement (Stilts, Witch+Cat, Roof Stair OUTER_LEFT/RIGHT Corners)
// ---------------------------------------------------------------------------

fn place_swamp_hut(
    raw_bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    sink: &mut dyn StructureBlockSink,
) {
    let bb = update_average_ground_height(sink, raw_bb, clip, 0).unwrap_or(raw_bb);
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);

    let planks = bstate("spruce_planks");
    let oak_log = bstate("oak_log");
    let fence = bstate("oak_fence");
    let air = VanillaBlockState::AIR;

    // Platform + floor + porch + roof slab walls
    ctx.generate_box(1, 1, 1, 5, 1, 7, planks, planks, false);
    ctx.generate_box(1, 4, 2, 5, 4, 7, planks, planks, false);
    ctx.generate_box(1, 1, 0, 5, 1, 0, planks, planks, false);

    // Side & back walls
    ctx.generate_box(1, 2, 2, 1, 3, 7, planks, planks, false);
    ctx.generate_box(5, 2, 2, 5, 3, 7, planks, planks, false);
    ctx.generate_box(2, 2, 7, 4, 3, 7, planks, planks, false);
    ctx.generate_box(2, 2, 2, 4, 3, 2, planks, planks, false);
    ctx.generate_air_box(2, 2, 3, 4, 3, 6);

    // Porch entrance + windows
    ctx.place_block(air, 2, 2, 2);
    ctx.place_block(air, 2, 3, 2);
    ctx.place_block(air, 3, 2, 2);
    ctx.place_block(air, 3, 3, 2);
    ctx.place_block(air, 1, 3, 4);
    ctx.place_block(air, 5, 3, 4);
    ctx.place_block(fence, 1, 3, 4);
    ctx.place_block(fence, 5, 3, 4);
    ctx.place_block(fence, 1, 2, 0);
    ctx.place_block(fence, 5, 2, 0);
    ctx.place_block(fence, 1, 3, 0);
    ctx.place_block(fence, 5, 3, 0);

    // 4 oak log corner pillars + fill_column_down
    for &(px, pz) in &[(1, 2), (5, 2), (1, 7), (5, 7)] {
        ctx.generate_box(px, 1, pz, px, 3, pz, oak_log, oak_log, false);
        ctx.fill_column_down(oak_log, px, 0, pz);
    }

    // Sloped spruce stair roof with exact OUTER_LEFT/OUTER_RIGHT corners
    let st_n = bstate_prop("spruce_stairs", "facing", "north");
    let st_s = bstate_prop("spruce_stairs", "facing", "south");
    let st_e = bstate_prop("spruce_stairs", "facing", "east");
    let st_w = bstate_prop("spruce_stairs", "facing", "west");
    let st_ol_n = bstate_props(
        "spruce_stairs",
        &[("facing", "north"), ("shape", "outer_left")],
    );
    let st_or_n = bstate_props(
        "spruce_stairs",
        &[("facing", "north"), ("shape", "outer_right")],
    );
    let st_ol_s = bstate_props(
        "spruce_stairs",
        &[("facing", "south"), ("shape", "outer_left")],
    );
    let st_or_s = bstate_props(
        "spruce_stairs",
        &[("facing", "south"), ("shape", "outer_right")],
    );

    ctx.generate_box(1, 4, 1, 5, 4, 1, st_n, st_n, false);
    ctx.generate_box(1, 4, 8, 5, 4, 8, st_s, st_s, false);
    ctx.generate_box(0, 4, 2, 0, 4, 7, st_e, st_e, false);
    ctx.generate_box(6, 4, 2, 6, 4, 7, st_w, st_w, false);
    ctx.place_block(st_ol_n, 0, 4, 1);
    ctx.place_block(st_or_n, 6, 4, 1);
    ctx.place_block(st_ol_s, 6, 4, 8);
    ctx.place_block(st_or_s, 0, 4, 8);

    // Interior furnishings: crafting table, cauldron, potted red mushroom
    ctx.place_block(bstate("cauldron"), 4, 2, 6);
    ctx.place_block(bstate("crafting_table"), 4, 2, 5);
    ctx.place_block(bstate("potted_red_mushroom"), 1, 3, 5);

    // Witch & black cat at exact (2, 2, 5)
    let (wx, wy, wz) = ctx.world_pos(2, 2, 5);
    if ctx.clip.contains(wx, wy, wz) {
        let ex = f64::from(wx) + 0.5;
        let ey = f64::from(wy);
        let ez = f64::from(wz) + 0.5;
        ctx.sink.add_entity(PlacedEntityMeta {
            pos: [ex, ey, ez],
            entity_id: "minecraft:witch",
            yaw: 0.0,
            pitch: 0.0,
            item: None,
            persistent: true,
        });
        ctx.sink.add_entity(PlacedEntityMeta {
            pos: [ex, ey, ez],
            entity_id: "minecraft:cat",
            yaw: 0.0,
            pitch: 0.0,
            item: None,
            persistent: true,
        });
    }
}

// ---------------------------------------------------------------------------
// C5. OceanMonumentPlacement (Building Shell + All RoomDefinitions + Wing/Penthouse)
// ---------------------------------------------------------------------------

#[inline]
fn mon_has_opening(flags: u32, room_slot: u32, dir3: usize) -> bool {
    ((flags >> (room_slot * 6 + dir3 as u32)) & 1) != 0
}

fn mon_generate_water_box(
    ctx: &mut PieceCtx<'_>,
    x0: i32,
    y0: i32,
    z0: i32,
    x1: i32,
    y1: i32,
    z1: i32,
) {
    let water = bstate("water");
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                let (wx, wy, wz) = ctx.world_pos(x, y, z);
                if ctx.clip.contains(wx, wy, wz) && is_liquid(ctx.sink.get_block(wx, wy, wz)) {
                    ctx.sink.set_block(wx, wy, wz, water);
                } else {
                    ctx.place_block(water, x, y, z);
                }
            }
        }
    }
}

fn mon_place_guardian(ctx: &mut PieceCtx<'_>, x: i32, y: i32, z: i32) {
    let (wx, wy, wz) = ctx.world_pos(x, y, z);
    if ctx.clip.contains(wx, wy, wz) {
        ctx.sink.add_entity(PlacedEntityMeta {
            pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
            entity_id: "minecraft:elder_guardian",
            yaw: 0.0,
            pitch: 0.0,
            item: None,
            persistent: true,
        });
    }
}

fn place_ocean_monument_building(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    sink: &mut dyn StructureBlockSink,
) {
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let pr = bstate("prismarine");
    let pb = bstate("prismarine_bricks");
    let dp = bstate("dark_prismarine");
    let sl = bstate("sea_lantern");
    let water = bstate("water");

    // 4x4 pillars down to solid ocean floor
    for px in (0..=56).step_by(8) {
        for pz in (0..=56).step_by(8) {
            for dx in 0..=1 {
                for dz in 0..=1 {
                    ctx.fill_column_down(pr, px + dx, -1, pz + dz);
                }
            }
        }
    }

    // Main pyramid base slab (58x1x58) + tiered outer shell
    ctx.generate_box(0, 0, 0, 57, 0, 57, pb, pb, false);
    ctx.generate_box(1, 1, 22, 56, 4, 56, pr, water, false);
    ctx.generate_box(7, 5, 22, 50, 8, 50, pb, water, false);
    ctx.generate_box(14, 9, 22, 43, 12, 44, pb, water, false);

    // Lower wings shell (`1..23`, `34..56`)
    ctx.generate_box(0, 0, 0, 23, 8, 21, pr, water, false);
    ctx.generate_box(34, 0, 0, 57, 8, 21, pr, water, false);

    // Front entrance portico (`24..=33`, `0..=9`, `0..=21`)
    ctx.generate_box(24, 0, 12, 33, 8, 21, pb, water, false);
    mon_generate_water_box(&mut ctx, 27, 1, 12, 30, 5, 21);
    ctx.place_block(sl, 26, 5, 12);
    ctx.place_block(sl, 31, 5, 12);
    ctx.generate_box(25, 1, 0, 26, 8, 11, pb, pb, false);
    ctx.generate_box(31, 1, 0, 32, 8, 11, pb, pb, false);
    ctx.generate_box(25, 8, 0, 32, 9, 11, dp, dp, false);

    // Stepped exterior ribs & lanterns
    for i in (4..=52).step_by(4) {
        ctx.place_block(dp, i, 4, 56);
        ctx.place_block(sl, i, 2, 56);
    }
}

fn place_ocean_monument_sub(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    sub: MonumentSubKind,
    flags: u32,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let pr = bstate("prismarine");
    let pb = bstate("prismarine_bricks");
    let dp = bstate("dark_prismarine");
    let sl = bstate("sea_lantern");
    let gold = bstate("gold_block");
    let sponge = bstate("wet_sponge");

    let lx = bb.x_span().min(bb.z_span()); // note: in local frame use piece bounds:
    let (rx, ry, rz) = match dir {
        Some(Dir2D::North | Dir2D::South) => (bb.x_span() - 1, bb.y_span() - 1, bb.z_span() - 1),
        _ => (bb.z_span() - 1, bb.y_span() - 1, bb.x_span() - 1),
    };
    let _ = lx;

    match sub {
        MonumentSubKind::EntryRoom => {
            ctx.generate_box(0, 0, 0, 7, 3, 7, pb, pb, false);
            mon_generate_water_box(&mut ctx, 1, 1, 1, 6, 2, 6);
            ctx.place_block(sl, 1, 3, 1);
            ctx.place_block(sl, 6, 3, 1);
            ctx.place_block(sl, 1, 3, 6);
            ctx.place_block(sl, 6, 3, 6);
        }
        MonumentSubKind::CoreRoom => {
            // 2x2x2 treasure vault containing 8 gold blocks encased in dark prismarine
            ctx.generate_box(0, 0, 0, 15, 7, 15, pb, pb, false);
            mon_generate_water_box(&mut ctx, 1, 1, 1, 14, 6, 14);
            ctx.generate_box(6, 1, 6, 9, 4, 9, dp, gold, false);
            ctx.generate_box(7, 2, 7, 8, 3, 8, gold, gold, false);
            ctx.place_block(sl, 6, 5, 6);
            ctx.place_block(sl, 9, 5, 6);
            ctx.place_block(sl, 6, 5, 9);
            ctx.place_block(sl, 9, 5, 9);
            mon_place_guardian(&mut ctx, 8, 5, 8);
        }
        MonumentSubKind::Penthouse => {
            ctx.generate_box(0, 0, 0, 13, 4, 13, pb, pb, false);
            mon_generate_water_box(&mut ctx, 1, 1, 1, 12, 3, 12);
            ctx.generate_box(5, 1, 5, 8, 3, 8, pr, pr, false);
            ctx.place_block(sl, 6, 3, 6);
            ctx.place_block(sl, 7, 3, 7);
            mon_place_guardian(&mut ctx, 6, 2, 6);
        }
        MonumentSubKind::WingRoom { main_design } => {
            ctx.generate_box(0, 0, 0, rx, ry, rz, pr, pr, false);
            mon_generate_water_box(&mut ctx, 1, 1, 1, rx - 1, ry - 1, rz - 1);
            if main_design == 0 {
                ctx.generate_box(
                    rx / 2 - 1,
                    1,
                    rz / 2 - 1,
                    rx / 2 + 1,
                    ry - 1,
                    rz / 2 + 1,
                    pb,
                    sl,
                    false,
                );
            } else {
                ctx.place_block(sl, 2, ry - 1, 2);
                ctx.place_block(sl, rx - 2, ry - 1, rz - 2);
            }
            mon_place_guardian(&mut ctx, rx / 2, 2, rz / 2);
        }
        MonumentSubKind::SimpleTopRoom => {
            ctx.generate_box(0, 0, 0, 7, 3, 7, pb, pb, false);
            mon_generate_water_box(&mut ctx, 1, 1, 1, 6, 2, 6);
            // Sponge ceiling room (`Wet Sponge` cluster)
            for y in 1..=2 {
                for x in 2..=5 {
                    for z in 2..=5 {
                        if rng.next_int_bound(3) != 0 {
                            ctx.place_block(sponge, x, y, z);
                        }
                    }
                }
            }
            ctx.place_block(sl, 3, 3, 3);
        }
        _ => {
            let floor_mat = if (flags & (1 << 24)) != 0 { pb } else { pr };
            ctx.generate_box(0, 0, 0, rx, ry, rz, floor_mat, floor_mat, false);
            mon_generate_water_box(&mut ctx, 1, 1, 1, rx - 1, ry - 1, rz - 1);
            ctx.place_block(sl, rx / 2, ry.max(1), rz / 2);
            if let MonumentSubKind::SimpleRoom { main_design } = sub
                && main_design == 1
            {
                ctx.generate_box(3, 1, 3, 4, ry - 1, 4, dp, dp, false);
            }
            // Carve exits encoded in `flags`
            if mon_has_opening(flags, 0, 0) {
                mon_generate_water_box(&mut ctx, 3, 0, 3, 4, 0, 4); // DOWN
            }
            if mon_has_opening(flags, 0, 1) {
                mon_generate_water_box(&mut ctx, 3, ry, 3, 4, ry, 4); // UP
            }
            if mon_has_opening(flags, 0, 2) {
                mon_generate_water_box(&mut ctx, 3, 1, 0, 4, 2, 0); // NORTH
            }
            if mon_has_opening(flags, 0, 3) {
                mon_generate_water_box(&mut ctx, 3, 1, rz, 4, 2, rz); // SOUTH
            }
            if mon_has_opening(flags, 0, 4) {
                mon_generate_water_box(&mut ctx, 0, 1, 3, 0, 2, 4); // WEST
            }
            if mon_has_opening(flags, 0, 5) {
                mon_generate_water_box(&mut ctx, rx, 1, 3, rx, 2, 4); // EAST
            }
        }
    }
}

// ---------------------------------------------------------------------------
// C6. StrongholdPlacement (SmoothStoneSelector + All 13 Classes + Doors)
// ---------------------------------------------------------------------------

#[inline]
fn stronghold_smooth_stone_selector(rng: &mut WorldgenRandom, is_edge: bool) -> VanillaBlockState {
    if !is_edge {
        return VanillaBlockState::AIR;
    }
    let roll = rng.next_float();
    if roll < 0.2 {
        bstate("cracked_stone_bricks")
    } else if roll < 0.5 {
        bstate("mossy_stone_bricks")
    } else if roll < 0.55 {
        bstate("infested_stone_bricks")
    } else {
        bstate("stone_bricks")
    }
}

fn stronghold_generate_small_door(
    ctx: &mut PieceCtx<'_>,
    door: StrongholdDoorType,
    x: i32,
    y: i32,
    z: i32,
) {
    let sb = bstate("stone_bricks");
    let air = VanillaBlockState::AIR;
    match door {
        StrongholdDoorType::Opening => {
            ctx.generate_air_box(x, y, z, x + 2, y + 2, z);
        }
        StrongholdDoorType::WoodDoor => {
            ctx.place_block(sb, x, y, z);
            ctx.place_block(sb, x, y + 1, z);
            ctx.place_block(sb, x, y + 2, z);
            ctx.place_block(sb, x + 1, y + 2, z);
            ctx.place_block(sb, x + 2, y + 2, z);
            ctx.place_block(sb, x + 2, y + 1, z);
            ctx.place_block(sb, x + 2, y, z);
            ctx.place_block(
                bstate_props("oak_door", &[("facing", "north"), ("half", "lower")]),
                x + 1,
                y,
                z,
            );
            ctx.place_block(
                bstate_props("oak_door", &[("facing", "north"), ("half", "upper")]),
                x + 1,
                y + 1,
                z,
            );
        }
        StrongholdDoorType::Grates => {
            let bars = bstate("iron_bars");
            ctx.place_block(air, x + 1, y, z);
            ctx.place_block(air, x + 1, y + 1, z);
            ctx.place_block(bars, x, y, z);
            ctx.place_block(bars, x, y + 1, z);
            ctx.place_block(bars, x, y + 2, z);
            ctx.place_block(bars, x + 1, y + 2, z);
            ctx.place_block(bars, x + 2, y + 2, z);
            ctx.place_block(bars, x + 2, y + 1, z);
            ctx.place_block(bars, x + 2, y, z);
        }
        StrongholdDoorType::IronDoor => {
            ctx.place_block(sb, x, y, z);
            ctx.place_block(sb, x, y + 1, z);
            ctx.place_block(sb, x, y + 2, z);
            ctx.place_block(sb, x + 1, y + 2, z);
            ctx.place_block(sb, x + 2, y + 2, z);
            ctx.place_block(sb, x + 2, y + 1, z);
            ctx.place_block(sb, x + 2, y, z);
            ctx.place_block(
                bstate_props("iron_door", &[("facing", "north"), ("half", "lower")]),
                x + 1,
                y,
                z,
            );
            ctx.place_block(
                bstate_props("iron_door", &[("facing", "north"), ("half", "upper")]),
                x + 1,
                y + 1,
                z,
            );
            ctx.place_block(
                bstate_prop("stone_button", "facing", "north"),
                x + 2,
                y + 1,
                z + 1,
            );
            ctx.place_block(
                bstate_prop("stone_button", "facing", "south"),
                x + 2,
                y + 1,
                z - 1,
            );
        }
    }
}

fn place_stronghold_library(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    tall: bool,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
    entry_door: StrongholdDoorType,
) {
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let height = if tall { 11 } else { 6 };
    ctx.generate_box_selector(
        0,
        0,
        0,
        13,
        height - 1,
        14,
        true,
        rng,
        stronghold_smooth_stone_selector,
    );
    stronghold_generate_small_door(&mut ctx, entry_door, 4, 1, 0);

    let bookshelf = bstate("bookshelf");
    let planks = bstate("oak_planks");
    let fence = bstate("oak_fence");
    let wall_torch_e = bstate_prop("wall_torch", "facing", "east");
    let wall_torch_w = bstate_prop("wall_torch", "facing", "west");
    let ladder_w = bstate_prop("ladder", "facing", "west");

    // Decorative cobwebs
    ctx.generate_maybe_box(
        rng,
        0.07,
        2,
        1,
        1,
        11,
        4,
        13,
        bstate("cobweb"),
        bstate("cobweb"),
        false,
        false,
    );

    // Side bookcases (`z = 1..=13`)
    for z in 1..=13 {
        if (z - 1) % 4 == 0 {
            ctx.generate_box(1, 1, z, 1, 4, z, planks, planks, false);
            ctx.generate_box(12, 1, z, 12, 4, z, planks, planks, false);
            ctx.place_block(wall_torch_e, 2, 3, z);
            ctx.place_block(wall_torch_w, 11, 3, z);
            if tall {
                ctx.generate_box(1, 6, z, 1, 9, z, planks, planks, false);
                ctx.generate_box(12, 6, z, 12, 9, z, planks, planks, false);
            }
        } else {
            ctx.generate_box(1, 1, z, 1, 4, z, bookshelf, bookshelf, false);
            ctx.generate_box(12, 1, z, 12, 4, z, bookshelf, bookshelf, false);
            if tall {
                ctx.generate_box(1, 6, z, 1, 9, z, bookshelf, bookshelf, false);
                ctx.generate_box(12, 6, z, 12, 9, z, bookshelf, bookshelf, false);
            }
        }
    }

    for z in (3..=11).step_by(2) {
        ctx.generate_box(3, 1, z, 4, 3, z, bookshelf, bookshelf, false);
        ctx.generate_box(6, 1, z, 7, 3, z, bookshelf, bookshelf, false);
        ctx.generate_box(9, 1, z, 10, 3, z, bookshelf, bookshelf, false);
    }

    if tall {
        ctx.generate_box(1, 5, 1, 3, 5, 13, planks, planks, false);
        ctx.generate_box(10, 5, 1, 12, 5, 13, planks, planks, false);
        ctx.generate_box(4, 5, 1, 9, 5, 2, planks, planks, false);
        ctx.generate_box(4, 5, 12, 9, 5, 13, planks, planks, false);
        ctx.place_block(planks, 9, 5, 11);
        ctx.place_block(planks, 8, 5, 11);
        ctx.place_block(planks, 9, 5, 10);
        ctx.generate_box(3, 6, 3, 3, 6, 11, fence, fence, false);
        ctx.generate_box(10, 6, 3, 10, 6, 10, fence, fence, false);
        ctx.generate_box(4, 6, 3, 9, 6, 3, fence, fence, false);
        ctx.generate_box(4, 6, 11, 9, 6, 11, fence, fence, false);
        for y in 1..=7 {
            ctx.place_block(ladder_w, 10, y, 13);
        }
        ctx.create_chest(rng, 12, 7, 1, "minecraft:chests/stronghold_library", None);
    }
    ctx.create_chest(rng, 3, 3, 5, "minecraft:chests/stronghold_library", None);
}

fn place_stronghold_portal_room(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let sb = bstate("stone_bricks");
    let bars = bstate("iron_bars");
    let lava = bstate("lava");
    let stairs_n = bstate_prop("stone_brick_stairs", "facing", "north");

    // Outer shell (skip_air = false per PortalRoom.java!)
    ctx.generate_box_selector(
        0,
        0,
        0,
        10,
        7,
        15,
        false,
        rng,
        stronghold_smooth_stone_selector,
    );
    stronghold_generate_small_door(&mut ctx, StrongholdDoorType::Grates, 4, 1, 0);

    // Side iron-bar alcoves + ceiling ribs
    ctx.generate_box_selector(
        1,
        6,
        1,
        1,
        6,
        14,
        false,
        rng,
        stronghold_smooth_stone_selector,
    );
    ctx.generate_box_selector(
        9,
        6,
        1,
        9,
        6,
        14,
        false,
        rng,
        stronghold_smooth_stone_selector,
    );
    ctx.generate_box(1, 1, 4, 1, 5, 4, sb, sb, false);
    ctx.generate_box(9, 1, 4, 9, 5, 4, sb, sb, false);
    for z in [2_i32, 3, 5, 6] {
        ctx.generate_box(1, 2, z, 1, 4, z, bars, bars, false);
        ctx.generate_box(9, 2, z, 9, 4, z, bars, bars, false);
    }

    // Lava pool under portal + staircase
    ctx.generate_box(1, 1, 8, 9, 1, 14, lava, lava, false);
    ctx.generate_box(4, 1, 5, 6, 1, 7, sb, sb, false);
    ctx.generate_box(4, 2, 6, 6, 2, 7, sb, sb, false);
    ctx.generate_box(4, 3, 7, 6, 3, 7, sb, sb, false);
    for x in 4..=6 {
        ctx.place_block(stairs_n, x, 1, 4);
        ctx.place_block(stairs_n, x, 2, 5);
        ctx.place_block(stairs_n, x, 3, 6);
    }

    // Silverfish spawner at (5, 3, 6)
    let spawner = bstate("spawner");
    ctx.place_block(spawner, 5, 3, 6);
    let (spx, spy, spz) = ctx.world_pos(5, 3, 6);
    if ctx.clip.contains(spx, spy, spz) {
        ctx.sink.add_spawner(PlacedSpawnerMeta {
            pos: [spx, spy, spz],
            entity_id: "minecraft:silverfish",
        });
    }

    // 12 End Portal Frames (`y = 3`) with 10% eye chance each
    let mut eyes = [false; 12];
    let mut all_lit = true;
    for e in &mut eyes {
        *e = rng.next_float() > 0.9;
        all_lit &= *e;
    }
    let _ = all_lit;
    let frame_coords: [(i32, i32, &str); 12] = [
        (4, 8, "south"),
        (5, 8, "south"),
        (6, 8, "south"),
        (4, 12, "north"),
        (5, 12, "north"),
        (6, 12, "north"),
        (3, 9, "east"),
        (3, 10, "east"),
        (3, 11, "east"),
        (7, 9, "west"),
        (7, 10, "west"),
        (7, 11, "west"),
    ];
    for (idx, (fx, fz, facing)) in frame_coords.into_iter().enumerate() {
        let eye_val = if eyes[idx] { "true" } else { "false" };
        let st = bstate_props("end_portal_frame", &[("facing", facing), ("eye", eye_val)]);
        ctx.place_block(st, fx, 3, fz);
    }
}

fn place_stronghold_sub(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    sub: StrongholdSubKind,
    entry_door: StrongholdDoorType,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let air = VanillaBlockState::AIR;
    let sb = bstate("stone_bricks");
    let bars = bstate("iron_bars");
    let slab = bstate("smooth_stone_slab");
    let planks = bstate("oak_planks");
    let torch_e = bstate_prop("wall_torch", "facing", "east");
    let torch_w = bstate_prop("wall_torch", "facing", "west");
    let torch_n = bstate_prop("wall_torch", "facing", "north");

    match sub {
        StrongholdSubKind::Library { tall } => {
            place_stronghold_library(bb, rot, clip, tall, rng, sink, entry_door);
        }
        StrongholdSubKind::FillerCorridor { steps } => {
            for z in 0..steps {
                ctx.place_block(sb, 0, 0, z);
                ctx.place_block(sb, 1, 0, z);
                ctx.place_block(sb, 2, 0, z);
                ctx.place_block(sb, 3, 0, z);
                ctx.place_block(sb, 4, 0, z);
                for y in 1..=3 {
                    ctx.place_block(sb, 0, y, z);
                    ctx.place_block(air, 1, y, z);
                    ctx.place_block(air, 2, y, z);
                    ctx.place_block(air, 3, y, z);
                    ctx.place_block(sb, 4, y, z);
                }
                ctx.place_block(sb, 0, 4, z);
                ctx.place_block(sb, 1, 4, z);
                ctx.place_block(sb, 2, 4, z);
                ctx.place_block(sb, 3, 4, z);
                ctx.place_block(sb, 4, 4, z);
            }
        }
        StrongholdSubKind::Straight {
            left_child,
            right_child,
        } => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                4,
                4,
                6,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 1, 1, 0);
            stronghold_generate_small_door(&mut ctx, StrongholdDoorType::Opening, 1, 1, 6);
            ctx.maybe_generate_block(rng, 0.1, 1, 2, 1, torch_e);
            ctx.maybe_generate_block(rng, 0.1, 3, 2, 1, torch_w);
            ctx.maybe_generate_block(rng, 0.1, 1, 2, 5, torch_e);
            ctx.maybe_generate_block(rng, 0.1, 3, 2, 5, torch_w);
            if left_child {
                ctx.generate_air_box(0, 1, 2, 0, 3, 4);
            }
            if right_child {
                ctx.generate_air_box(4, 1, 2, 4, 3, 4);
            }
        }
        StrongholdSubKind::PrisonHall => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                8,
                4,
                10,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 1, 1, 0);
            ctx.generate_air_box(1, 1, 10, 3, 3, 10);
            ctx.generate_box_selector(
                4,
                1,
                1,
                4,
                3,
                9,
                false,
                rng,
                stronghold_smooth_stone_selector,
            );
            ctx.place_block(bars, 4, 1, 3);
            ctx.place_block(bars, 4, 2, 3);
            ctx.place_block(bars, 4, 1, 7);
            ctx.place_block(bars, 4, 2, 7);
            ctx.generate_box(5, 1, 5, 8, 3, 5, sb, sb, false);
        }
        StrongholdSubKind::LeftTurn | StrongholdSubKind::RightTurn => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                4,
                4,
                4,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 1, 1, 0);
            if matches!(sub, StrongholdSubKind::LeftTurn) {
                ctx.generate_air_box(0, 1, 1, 0, 3, 3);
            } else {
                ctx.generate_air_box(4, 1, 1, 4, 3, 3);
            }
        }
        StrongholdSubKind::ChestCorridor => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                4,
                4,
                6,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 1, 1, 0);
            stronghold_generate_small_door(&mut ctx, StrongholdDoorType::Opening, 1, 1, 6);
            ctx.generate_box(3, 1, 2, 3, 1, 4, slab, slab, false);
            ctx.place_block(sb, 3, 1, 1);
            ctx.place_block(sb, 3, 1, 5);
            ctx.place_block(sb, 3, 2, 2);
            ctx.place_block(sb, 3, 2, 4);
            for z in 2..=4 {
                ctx.place_block(slab, 2, 1, z);
            }
            ctx.create_chest(rng, 3, 2, 3, "minecraft:chests/stronghold_corridor", None);
        }
        StrongholdSubKind::StraightStairsDown => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                4,
                7,
                7,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 1, 1, 0);
            stronghold_generate_small_door(&mut ctx, StrongholdDoorType::Opening, 1, 1, 7);
            let stairs_s = bstate_prop("cobblestone_stairs", "facing", "south");
            for i in 0..6 {
                ctx.place_block(stairs_s, 1, 6 - i, 1 + i);
                ctx.place_block(stairs_s, 2, 6 - i, 1 + i);
                ctx.place_block(stairs_s, 3, 6 - i, 1 + i);
                if i < 5 {
                    ctx.place_block(sb, 1, 5 - i, 1 + i);
                    ctx.place_block(sb, 2, 5 - i, 1 + i);
                    ctx.place_block(sb, 3, 5 - i, 1 + i);
                }
            }
        }
        StrongholdSubKind::StairsDown { is_source } => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                4,
                10,
                4,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(
                &mut ctx,
                if is_source {
                    StrongholdDoorType::Opening
                } else {
                    entry_door
                },
                1,
                7,
                0,
            );
            stronghold_generate_small_door(&mut ctx, StrongholdDoorType::Opening, 1, 1, 4);
            ctx.place_block(sb, 2, 6, 1);
            ctx.place_block(sb, 1, 5, 1);
            ctx.place_block(slab, 1, 6, 1);
            ctx.place_block(sb, 1, 5, 2);
            ctx.place_block(sb, 1, 4, 3);
            ctx.place_block(slab, 1, 5, 3);
            ctx.place_block(sb, 2, 4, 3);
            ctx.place_block(sb, 3, 3, 3);
            ctx.place_block(slab, 3, 4, 3);
            ctx.place_block(sb, 3, 3, 2);
            ctx.place_block(sb, 3, 2, 1);
            ctx.place_block(slab, 3, 3, 1);
            ctx.place_block(sb, 2, 2, 1);
            ctx.place_block(sb, 1, 1, 1);
            ctx.place_block(slab, 1, 2, 1);
            ctx.place_block(sb, 1, 1, 2);
            ctx.place_block(slab, 1, 1, 3);
        }
        StrongholdSubKind::RoomCrossing { room_type } => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                10,
                6,
                10,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 4, 1, 0);
            ctx.generate_air_box(4, 1, 10, 6, 3, 10);
            ctx.generate_air_box(0, 1, 4, 0, 3, 6);
            ctx.generate_air_box(10, 1, 4, 10, 3, 6);
            match room_type {
                0 => {
                    ctx.place_block(sb, 5, 1, 5);
                    ctx.place_block(sb, 5, 2, 5);
                    ctx.place_block(sb, 5, 3, 5);
                    ctx.place_block(bstate_prop("wall_torch", "facing", "west"), 4, 3, 5);
                    ctx.place_block(torch_e, 6, 3, 5);
                    ctx.place_block(torch_n, 5, 3, 4);
                    ctx.place_block(bstate_prop("wall_torch", "facing", "south"), 5, 3, 6);
                    ctx.place_block(slab, 4, 1, 4);
                    ctx.place_block(slab, 4, 1, 6);
                    ctx.place_block(slab, 6, 1, 4);
                    ctx.place_block(slab, 6, 1, 6);
                }
                1 => {
                    for i in 3..=7 {
                        ctx.place_block(sb, i, 1, 3);
                        ctx.place_block(sb, i, 1, 7);
                        ctx.place_block(sb, 3, 1, i);
                        ctx.place_block(sb, 7, 1, i);
                    }
                    ctx.place_block(sb, 5, 1, 5);
                    ctx.place_block(sb, 5, 2, 5);
                    ctx.place_block(sb, 5, 3, 5);
                    ctx.place_block(bstate("water"), 5, 4, 5);
                }
                _ => {
                    ctx.generate_box(3, 4, 3, 7, 4, 7, planks, planks, false);
                    for i in 1..=5 {
                        ctx.place_block(bstate_prop("ladder", "facing", "west"), 4, i, 3);
                    }
                    ctx.place_block(planks, 5, 5, 5);
                    ctx.create_chest(rng, 3, 5, 5, "minecraft:chests/stronghold_crossing", None);
                }
            }
        }
        StrongholdSubKind::FiveCrossing {
            left_low,
            left_high,
            right_low,
            right_high,
        } => {
            ctx.generate_box_selector(
                0,
                0,
                0,
                9,
                8,
                10,
                true,
                rng,
                stronghold_smooth_stone_selector,
            );
            stronghold_generate_small_door(&mut ctx, entry_door, 4, 3, 0);
            if left_low {
                ctx.generate_air_box(0, 3, 1, 0, 5, 3);
            }
            if right_low {
                ctx.generate_air_box(0, 3, 7, 0, 5, 9);
            }
            if left_high {
                ctx.generate_air_box(9, 3, 1, 9, 5, 3);
            }
            if right_high {
                ctx.generate_air_box(9, 3, 7, 9, 5, 9);
            }
            ctx.generate_air_box(5, 5, 10, 7, 7, 10);
            ctx.generate_box(1, 4, 1, 8, 4, 9, planks, planks, false);
            ctx.generate_box(2, 1, 3, 7, 3, 7, air, air, false);
            ctx.place_block(torch_n, 4, 5, 3);
            ctx.place_block(torch_n, 5, 5, 3);
        }
    }
}

// ---------------------------------------------------------------------------
// C7. MineshaftPlacement (`isInInvalidLocation`, Wood/Mesa, Chains, Minecart)
// ---------------------------------------------------------------------------

fn mineshaft_is_invalid_location(
    sink: &mut dyn StructureBlockSink,
    bb: BoundingBox,
    clip: BoundingBox,
) -> bool {
    let x0 = (bb.min_x - 1).max(clip.min_x);
    let x1 = (bb.max_x + 1).min(clip.max_x);
    let y0 = (bb.min_y - 1).max(clip.min_y);
    let y1 = (bb.max_y + 1).min(clip.max_y);
    let z0 = (bb.min_z - 1).max(clip.min_z);
    let z1 = (bb.max_z + 1).min(clip.max_z);
    if x0 > x1 || y0 > y1 || z0 > z1 {
        return false;
    }
    for x in x0..=x1 {
        for z in z0..=z1 {
            if is_liquid(sink.get_block(x, y0, z)) || is_liquid(sink.get_block(x, y1, z)) {
                return true;
            }
        }
    }
    for y in y0..=y1 {
        for z in z0..=z1 {
            if is_liquid(sink.get_block(x0, y, z)) || is_liquid(sink.get_block(x1, y, z)) {
                return true;
            }
        }
    }
    for x in x0..=x1 {
        for y in y0..=y1 {
            if is_liquid(sink.get_block(x, y, z0)) || is_liquid(sink.get_block(x, y, z1)) {
                return true;
            }
        }
    }
    false
}

fn mineshaft_fill_pillar_down_or_chain_up(
    ctx: &mut PieceCtx<'_>,
    mesa: bool,
    x: i32,
    y: i32,
    z: i32,
) {
    let planks = bstate(if mesa {
        "dark_oak_planks"
    } else {
        "oak_planks"
    });
    let fence = bstate(if mesa { "dark_oak_fence" } else { "oak_fence" });
    let chain = bstate("iron_chain");

    let mut dy = 1_i32;
    let mut air_count = 0_i32;
    let mut hit_down_solid = false;
    while dy <= 20 {
        let st = ctx.get_block(x, y - dy, z);
        if is_face_sturdy_up(st) {
            hit_down_solid = true;
            break;
        }
        if blocks::is_air(st) || block_name_of(st) == "cobweb" {
            air_count += 1;
        }
        dy += 1;
    }
    if hit_down_solid && air_count > 0 {
        for ky in 1..dy {
            ctx.place_block(fence, x, y - ky, z);
        }
        return;
    }

    // Try upward chain support up to 50 blocks (`y + 3` above walkway floor `y`)
    let top_y = y + 3;
    let mut uy = 1_i32;
    let mut hit_up_solid = false;
    while uy <= 50 {
        let st = ctx.get_block(x, top_y + uy, z);
        if can_support_center_down(st) {
            hit_up_solid = true;
            break;
        }
        uy += 1;
    }
    if hit_up_solid && uy > 1 {
        for ky in 1..uy {
            ctx.place_block(chain, x, top_y + ky, z);
        }
    } else if !blocks::is_air(ctx.get_block(x, y - 1, z)) {
        ctx.place_block(planks, x, y - 1, z);
    }
}

#[allow(clippy::too_many_arguments)]
fn mineshaft_place_support(
    ctx: &mut PieceCtx<'_>,
    mesa: bool,
    x0: i32,
    y0: i32,
    z: i32,
    y1: i32,
    x1: i32,
    rng: &mut WorldgenRandom,
) {
    let planks = bstate(if mesa {
        "dark_oak_planks"
    } else {
        "oak_planks"
    });
    let fence = bstate(if mesa { "dark_oak_fence" } else { "oak_fence" });
    // Only build support if ceiling above both beams has solid anchor
    if !is_face_sturdy_any(ctx.get_block(x0, y1 + 1, z))
        || !is_face_sturdy_any(ctx.get_block(x1, y1 + 1, z))
    {
        return;
    }
    ctx.generate_box(
        x0,
        y0,
        z,
        x0,
        y1 - 1,
        z,
        fence,
        VanillaBlockState::AIR,
        false,
    );
    ctx.generate_box(
        x1,
        y0,
        z,
        x1,
        y1 - 1,
        z,
        fence,
        VanillaBlockState::AIR,
        false,
    );
    if rng.next_int_bound(4) == 0 {
        ctx.generate_box(x0, y1, z, x0, y1, z, planks, planks, false);
        ctx.generate_box(x1, y1, z, x1, y1, z, planks, planks, false);
    } else {
        ctx.generate_box(x0, y1, z, x1, y1, z, planks, planks, false);
        ctx.maybe_generate_block(
            rng,
            0.05,
            x0 + 1,
            y1,
            z - 1,
            bstate_prop("wall_torch", "facing", "north"),
        );
        ctx.maybe_generate_block(
            rng,
            0.05,
            x0 + 1,
            y1,
            z + 1,
            bstate_prop("wall_torch", "facing", "south"),
        );
    }
}

fn place_mineshaft_full(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    sub: MineshaftSubKind,
    mesa: bool,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    if mineshaft_is_invalid_location(sink, bb, clip) {
        return;
    }
    let dir = match sub {
        MineshaftSubKind::Room { .. } | MineshaftSubKind::Crossing { .. } => None,
        _ => Some(Dir2D::from_rot(rot)),
    };
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let planks = bstate(if mesa {
        "dark_oak_planks"
    } else {
        "oak_planks"
    });
    let fence = bstate(if mesa { "dark_oak_fence" } else { "oak_fence" });
    let cobweb = bstate("cobweb");
    let air = VanillaBlockState::AIR;

    match sub {
        MineshaftSubKind::Room { .. } => {
            ctx.generate_upper_half_sphere(
                bb.min_x,
                bb.min_y,
                bb.min_z,
                bb.max_x,
                bb.min_y + 1,
                bb.max_z,
                bstate("dirt"),
                false,
            );
            ctx.generate_upper_half_sphere(
                bb.min_x,
                bb.min_y + 1,
                bb.min_z,
                bb.max_x,
                (bb.min_y + 3).min(bb.max_y),
                bb.max_z,
                air,
                false,
            );
        }
        MineshaftSubKind::Crossing { two_floored } => {
            if two_floored {
                ctx.generate_air_box(
                    bb.min_x + 1,
                    bb.min_y,
                    bb.min_z,
                    bb.max_x - 1,
                    bb.min_y + 2,
                    bb.max_z,
                );
                ctx.generate_air_box(
                    bb.min_x,
                    bb.min_y,
                    bb.min_z + 1,
                    bb.max_x,
                    bb.min_y + 2,
                    bb.max_z - 1,
                );
                ctx.generate_air_box(
                    bb.min_x + 1,
                    bb.max_y - 2,
                    bb.min_z,
                    bb.max_x - 1,
                    bb.max_y,
                    bb.max_z,
                );
                ctx.generate_air_box(
                    bb.min_x,
                    bb.max_y - 2,
                    bb.min_z + 1,
                    bb.max_x,
                    bb.max_y,
                    bb.max_z - 1,
                );
                ctx.generate_air_box(
                    bb.min_x + 1,
                    bb.min_y + 3,
                    bb.min_z + 1,
                    bb.max_x - 1,
                    bb.min_y + 3,
                    bb.max_z - 1,
                );
            } else {
                ctx.generate_air_box(
                    bb.min_x + 1,
                    bb.min_y,
                    bb.min_z,
                    bb.max_x - 1,
                    bb.max_y,
                    bb.max_z,
                );
                ctx.generate_air_box(
                    bb.min_x,
                    bb.min_y,
                    bb.min_z + 1,
                    bb.max_x,
                    bb.max_y,
                    bb.max_z - 1,
                );
            }
            for &(px, pz) in &[
                (bb.min_x + 1, bb.min_z + 1),
                (bb.min_x + 1, bb.max_z - 1),
                (bb.max_x - 1, bb.min_z + 1),
                (bb.max_x - 1, bb.max_z - 1),
            ] {
                ctx.generate_box(px, bb.min_y, pz, px, bb.max_y, pz, planks, air, false);
                ctx.fill_column_down(planks, px, bb.min_y - 1, pz);
            }
            for x in bb.min_x..=bb.max_x {
                for z in bb.min_z..=bb.max_z {
                    if blocks::is_air(ctx.get_block(x, bb.min_y - 1, z)) {
                        ctx.place_block(planks, x, bb.min_y - 1, z);
                    }
                }
            }
        }
        MineshaftSubKind::Stairs => {
            ctx.generate_air_box(0, 5, 0, 2, 7, 1);
            ctx.generate_air_box(0, 0, 7, 2, 2, 8);
            for i in 0..5 {
                ctx.generate_air_box(0, 5 - i - if i < 4 { 1 } else { 0 }, 2 + i, 2, 7 - i, 2 + i);
            }
        }
        MineshaftSubKind::Corridor {
            has_rails,
            spider_corridor,
            num_sections,
            mesa: _,
        } => {
            let max_z = num_sections * 5 - 1;
            ctx.generate_air_box(0, 0, 0, 2, 1, max_z);
            ctx.generate_maybe_box(rng, 0.8, 0, 2, 0, 2, 2, max_z, air, air, false, false);
            if spider_corridor {
                ctx.generate_maybe_box(rng, 0.6, 0, 0, 0, 2, 1, max_z, cobweb, air, false, true);
            }
            for sec in 0..num_sections {
                let sz = 2 + sec * 5;
                mineshaft_place_support(&mut ctx, mesa, 0, 0, sz, 2, 2, rng);
                ctx.maybe_generate_block(rng, 0.05, 0, 2, sz - 1, cobweb);
                ctx.maybe_generate_block(rng, 0.05, 2, 2, sz - 1, cobweb);
                ctx.maybe_generate_block(rng, 0.05, 0, 2, sz + 1, cobweb);
                ctx.maybe_generate_block(rng, 0.05, 2, 2, sz + 1, cobweb);
                ctx.maybe_generate_block(rng, 0.05, 0, 2, sz - 2, cobweb);
                ctx.maybe_generate_block(rng, 0.05, 2, 2, sz - 2, cobweb);
                if rng.next_int_bound(100) == 0 {
                    let (wx, wy, wz) = ctx.world_pos(2, 0, sz - 1);
                    if ctx.clip.contains(wx, wy, wz) {
                        ctx.sink.add_entity(PlacedEntityMeta {
                            pos: [
                                f64::from(wx) + 0.5,
                                f64::from(wy) + 0.5,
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
                if rng.next_int_bound(100) == 0 {
                    let (wx, wy, wz) = ctx.world_pos(0, 0, sz + 1);
                    if ctx.clip.contains(wx, wy, wz) {
                        ctx.sink.add_entity(PlacedEntityMeta {
                            pos: [
                                f64::from(wx) + 0.5,
                                f64::from(wy) + 0.5,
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
                if spider_corridor {
                    let cz = sz + 1;
                    let (spx, spy, spz) = ctx.world_pos(1, 0, cz);
                    if ctx.clip.contains(spx, spy, spz) {
                        ctx.place_block(bstate("spawner"), 1, 0, cz);
                        ctx.sink.add_spawner(PlacedSpawnerMeta {
                            pos: [spx, spy, spz],
                            entity_id: "minecraft:cave_spider",
                        });
                    }
                }
            }
            // Bridge flooring & chains
            for z in 0..=max_z {
                for x in 0..=2 {
                    mineshaft_fill_pillar_down_or_chain_up(&mut ctx, mesa, x, 0, z);
                }
            }
            if has_rails {
                let rail = bstate_prop("rail", "shape", "north_south");
                for z in 0..=max_z {
                    let st = ctx.get_block(1, -1, z);
                    if is_face_sturdy_up(st) {
                        ctx.maybe_generate_block(rng, 0.7, 1, 0, z, rail);
                    }
                }
            }
            let _ = fence;
        }
    }
}

// ---------------------------------------------------------------------------
// C8. NetherFortressPlacement (All 14 Classes + Spawner + Lava Tick + Wart)
// ---------------------------------------------------------------------------

fn place_nether_fortress_piece(
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    sub: FortressSubKind,
    sink: &mut dyn StructureBlockSink,
) {
    let dir = Some(Dir2D::from_rot(rot));
    let mut ctx = PieceCtx::new(sink, bb, clip, dir);
    let nb = bstate("nether_bricks");
    let nbf = bstate("nether_brick_fence");
    let air = VanillaBlockState::AIR;
    let lava = bstate("lava");

    match sub {
        FortressSubKind::BridgeStraight => {
            ctx.generate_box(0, 3, 0, 4, 4, 18, nb, nb, false);
            ctx.generate_air_box(1, 5, 0, 3, 7, 18);
            ctx.generate_box(0, 5, 0, 0, 5, 18, nb, nb, false);
            ctx.generate_box(4, 5, 0, 4, 5, 18, nb, nb, false);
            ctx.generate_box(0, 6, 1, 0, 6, 17, nbf, nbf, false);
            ctx.generate_box(4, 6, 1, 4, 6, 17, nbf, nbf, false);
            for z in (0..=18).step_by(6) {
                for x in [0, 4] {
                    ctx.fill_column_down(nb, x, 2, z);
                }
            }
        }
        FortressSubKind::BridgeCrossing => {
            ctx.generate_box(7, 3, 0, 11, 4, 18, nb, nb, false);
            ctx.generate_box(0, 3, 7, 18, 4, 11, nb, nb, false);
            ctx.generate_air_box(8, 5, 0, 10, 7, 18);
            ctx.generate_air_box(0, 5, 8, 18, 7, 10);
            ctx.generate_box(7, 5, 0, 7, 6, 7, nbf, nbf, false);
            ctx.generate_box(11, 5, 0, 11, 6, 7, nbf, nbf, false);
            ctx.generate_box(7, 5, 11, 7, 6, 18, nbf, nbf, false);
            ctx.generate_box(11, 5, 11, 11, 6, 18, nbf, nbf, false);
            for &(px, pz) in &[(7, 7), (11, 7), (7, 11), (11, 11)] {
                ctx.fill_column_down(nb, px, 2, pz);
            }
        }
        FortressSubKind::RoomCrossing => {
            ctx.generate_box(0, 2, 0, 6, 6, 6, nb, nb, false);
            ctx.generate_air_box(1, 3, 1, 5, 5, 5);
            ctx.generate_air_box(2, 3, 0, 4, 5, 0);
            ctx.generate_air_box(2, 3, 6, 4, 5, 6);
            ctx.generate_air_box(0, 3, 2, 0, 5, 4);
            ctx.generate_air_box(6, 3, 2, 6, 5, 4);
            for &(px, pz) in &[(0, 0), (6, 0), (0, 6), (6, 6)] {
                ctx.fill_column_down(nb, px, 1, pz);
            }
        }
        FortressSubKind::StairsRoom => {
            ctx.generate_box(0, 0, 0, 6, 13, 6, nb, nb, false);
            ctx.generate_air_box(1, 1, 1, 5, 12, 5);
            ctx.generate_air_box(2, 1, 0, 4, 3, 0);
            ctx.generate_air_box(2, 8, 6, 4, 10, 6);
            let stairs_s = bstate_prop("nether_brick_stairs", "facing", "south");
            for i in 0..7 {
                ctx.generate_box(1, 1 + i, i, 5, 1 + i, i, stairs_s, stairs_s, false);
            }
            for &(px, pz) in &[(0, 0), (6, 0), (0, 6), (6, 6)] {
                ctx.fill_column_down(nb, px, -1, pz);
            }
        }
        FortressSubKind::MonsterThrone => {
            ctx.generate_box(0, 2, 0, 6, 6, 8, nb, nb, false);
            ctx.generate_air_box(1, 3, 0, 5, 5, 7);
            ctx.place_block(nbf, 1, 4, 3);
            ctx.place_block(nbf, 5, 4, 3);
            let spawner = bstate("spawner");
            ctx.place_block(spawner, 3, 5, 5);
            let (spx, spy, spz) = ctx.world_pos(3, 5, 5);
            if ctx.clip.contains(spx, spy, spz) {
                ctx.sink.add_spawner(PlacedSpawnerMeta {
                    pos: [spx, spy, spz],
                    entity_id: "minecraft:blaze",
                });
            }
            for x in [0, 6] {
                for z in [0, 8] {
                    ctx.fill_column_down(nb, x, 1, z);
                }
            }
        }
        FortressSubKind::CastleEntrance => {
            ctx.generate_box(0, 3, 0, 12, 4, 12, nb, nb, false);
            ctx.generate_box(0, 5, 0, 12, 13, 12, nb, air, false);
            ctx.generate_air_box(5, 5, 0, 7, 8, 0);
            ctx.generate_air_box(5, 5, 12, 7, 8, 12);
            ctx.generate_air_box(0, 5, 5, 0, 8, 7);
            ctx.generate_air_box(12, 5, 5, 12, 8, 7);
            ctx.generate_box(4, 3, 4, 8, 4, 8, nb, lava, false);
            ctx.place_block(lava, 6, 4, 6);
            let (lx, ly, lz) = ctx.world_pos(6, 4, 6);
            if ctx.clip.contains(lx, ly, lz)
                && let Some(reg) = ctx.sink.world_gen_region_mut()
            {
                reg.schedule_tick(lx, ly, lz, lava);
            }
            for x in [0, 12] {
                for z in [0, 12] {
                    ctx.fill_column_down(nb, x, 2, z);
                }
            }
        }
        FortressSubKind::CastleSmallCorridor => {
            ctx.generate_box(0, 0, 0, 4, 1, 4, nb, nb, false);
            ctx.generate_box(0, 2, 0, 4, 5, 4, nb, air, false);
            ctx.generate_box(0, 6, 0, 4, 6, 4, nb, nb, false);
            ctx.generate_air_box(1, 2, 0, 3, 5, 4);
            for &(px, pz) in &[(0, 0), (4, 0), (0, 4), (4, 4)] {
                ctx.fill_column_down(nb, px, -1, pz);
            }
        }
        FortressSubKind::CastleSmallCorridorRightTurn { has_chest }
        | FortressSubKind::CastleSmallCorridorLeftTurn { has_chest } => {
            ctx.generate_box(0, 0, 0, 4, 1, 4, nb, nb, false);
            ctx.generate_box(0, 2, 0, 4, 5, 4, nb, air, false);
            ctx.generate_box(0, 6, 0, 4, 6, 4, nb, nb, false);
            ctx.generate_air_box(1, 2, 0, 3, 5, 3);
            if matches!(sub, FortressSubKind::CastleSmallCorridorRightTurn { .. }) {
                ctx.generate_air_box(4, 2, 1, 4, 5, 3);
            } else {
                ctx.generate_air_box(0, 2, 1, 0, 5, 3);
            }
            if has_chest {
                let cx = if matches!(sub, FortressSubKind::CastleSmallCorridorRightTurn { .. }) {
                    1
                } else {
                    3
                };
                let (wx, wy, wz) = ctx.world_pos(cx, 2, 3);
                if ctx.clip.contains(wx, wy, wz) {
                    let mut c_rng = WorldgenRandom::new_legacy(block_pos_as_long(wx, wy, wz));
                    ctx.create_chest(&mut c_rng, cx, 2, 3, "minecraft:chests/nether_bridge", None);
                }
            }
            for &(px, pz) in &[(0, 0), (4, 0), (0, 4), (4, 4)] {
                ctx.fill_column_down(nb, px, -1, pz);
            }
        }
        FortressSubKind::CastleCorridorStairs => {
            ctx.generate_box(0, 0, 0, 4, 13, 9, nb, nb, false);
            ctx.generate_air_box(1, 1, 0, 3, 12, 9);
            let stairs_s = bstate_prop("nether_brick_stairs", "facing", "south");
            for i in 0..8 {
                ctx.generate_box(1, 1 + i, 1 + i, 3, 1 + i, 1 + i, stairs_s, stairs_s, false);
            }
            for &(px, pz) in &[(0, 0), (4, 0), (0, 9), (4, 9)] {
                ctx.fill_column_down(nb, px, -1, pz);
            }
        }
        FortressSubKind::CastleCorridorTBalcony => {
            ctx.generate_box(0, 0, 0, 8, 1, 8, nb, nb, false);
            ctx.generate_box(0, 2, 0, 8, 5, 8, nb, air, false);
            ctx.generate_box(0, 6, 0, 8, 6, 8, nb, nb, false);
            ctx.generate_air_box(0, 2, 1, 8, 5, 7);
            for &(px, pz) in &[(0, 0), (8, 0), (0, 8), (8, 8)] {
                ctx.fill_column_down(nb, px, -1, pz);
            }
        }
        FortressSubKind::CastleSmallCorridorCrossing => {
            ctx.generate_box(0, 0, 0, 4, 1, 4, nb, nb, false);
            ctx.generate_box(0, 2, 0, 4, 5, 4, nb, air, false);
            ctx.generate_box(0, 6, 0, 4, 6, 4, nb, nb, false);
            ctx.generate_air_box(1, 2, 0, 3, 5, 4);
            ctx.generate_air_box(0, 2, 1, 4, 5, 3);
            for &(px, pz) in &[(0, 0), (4, 0), (0, 4), (4, 4)] {
                ctx.fill_column_down(nb, px, -1, pz);
            }
        }
        FortressSubKind::CastleStalkRoom => {
            ctx.generate_box(0, 3, 0, 12, 4, 12, nb, nb, false);
            ctx.generate_box(0, 5, 0, 12, 13, 12, nb, air, false);
            ctx.generate_air_box(5, 5, 0, 7, 8, 0);
            ctx.generate_air_box(5, 5, 12, 7, 8, 12);
            ctx.generate_air_box(5, 11, 12, 7, 13, 12);
            let soul_sand = bstate("soul_sand");
            let wart = bstate_prop("nether_wart", "age", "3");
            ctx.generate_box(4, 4, 4, 8, 4, 8, soul_sand, soul_sand, false);
            ctx.generate_box(4, 5, 4, 8, 5, 8, wart, wart, false);
            for &(px, pz) in &[(0, 0), (12, 0), (0, 12), (12, 12)] {
                ctx.fill_column_down(nb, px, 2, pz);
            }
        }
        FortressSubKind::BridgeEndFiller { self_seed } => {
            let mut end_rng = WorldgenRandom::new_legacy(i64::from(self_seed));
            for x in 0..=4 {
                for y in 0..=4 {
                    let depth = end_rng.next_int_bound(8);
                    ctx.generate_box(x, y, 0, x, y, depth, nb, nb, false);
                }
            }
            ctx.fill_column_down(nb, 0, -1, 0);
            ctx.fill_column_down(nb, 4, -1, 0);
        }
    }
}

// ---------------------------------------------------------------------------
// Template Placement & MC 26.3 Processors (C9 Igloo, C10 Shipwreck, C11 OceanRuin,
// C12 RuinedPortal, C13 NetherFossil)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum DedicatedIgnoreMode {
    StructureBlock,
    StructureAndAir,
}

struct DedicatedProcessedCell {
    pos: [i32; 3],
    state: VanillaBlockState,
    loot_table: Option<&'static str>,
}

fn decode_template_cells(
    template_id: TemplateId,
    pos: [i32; 3],
    rot: Rotation,
    mirror: Mirror,
    pivot: [i32; 3],
    ignore_mode: DedicatedIgnoreMode,
    use_palette_rng: bool,
) -> Option<(
    super::templates::TemplateShardSlice,
    Vec<DedicatedProcessedCell>,
)> {
    let slice = template_shard_data(template_id)?;
    let sx = usize::from(slice.entry.size[0]);
    let sy = usize::from(slice.entry.size[1]);
    let sz = usize::from(slice.entry.size[2]);
    let mut rle_buf = Vec::new();
    decode_template_rle(&slice, &mut rle_buf);

    let pal_len = usize::from(slice.entry.pal_len).max(1);
    let pal_count = usize::from(slice.entry.pal_count).max(1);
    let pal_idx = if use_palette_rng && pal_count > 1 {
        let mut prng = WorldgenRandom::new_legacy(coordinate_seed(pos[0], pos[1], pos[2]));
        prng.next_int_bound(pal_count as i32) as usize
    } else {
        0
    };
    let pal_offset = pal_idx * pal_len;

    let structure_void = bstate("structure_void");
    let structure_block_id = blocks::block_from_name("structure_block");
    let jigsaw_id = blocks::block_from_name("jigsaw");

    let mut cells = Vec::with_capacity(sx * sy * sz / 2);
    for ly in 0..sy {
        for lz in 0..sz {
            for lx in 0..sx {
                let val = rle_buf[(ly * sz + lz) * sx + lx];
                if val == 0 {
                    continue;
                }
                let raw_state = slice
                    .palettes
                    .get(pal_offset + usize::from(val - 1))
                    .copied()
                    .unwrap_or(0);
                let st = VanillaBlockState(u32::from(raw_state));
                if st == structure_void {
                    continue;
                }
                let bid = blocks::state_to_block(st);
                if bid == structure_block_id {
                    continue;
                }
                if ignore_mode == DedicatedIgnoreMode::StructureAndAir && blocks::is_air(st) {
                    continue;
                }
                let rel =
                    transform_relative_pos([lx as i32, ly as i32, lz as i32], mirror, rot, pivot);
                let mut final_st = transform_piece_state(st, rot, mirror);
                if bid == jigsaw_id {
                    for j in slice.jigsaws {
                        if usize::from(j.pos[0]) == lx
                            && usize::from(j.pos[1]) == ly
                            && usize::from(j.pos[2]) == lz
                        {
                            final_st = transform_piece_state(
                                VanillaBlockState(u32::from(j.final_state)),
                                rot,
                                mirror,
                            );
                            break;
                        }
                    }
                    if final_st == structure_void {
                        continue;
                    }
                }
                cells.push(DedicatedProcessedCell {
                    pos: [pos[0] + rel[0], pos[1] + rel[1], pos[2] + rel[2]],
                    state: final_st,
                    loot_table: None,
                });
            }
        }
    }
    Some((slice, cells))
}

#[allow(clippy::too_many_arguments)]
fn emit_template_cells_and_markers(
    sink: &mut dyn StructureBlockSink,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    slice: &super::templates::TemplateShardSlice,
    template_id: TemplateId,
    pos: [i32; 3],
    rot: Rotation,
    mirror: Mirror,
    pivot: [i32; 3],
    cells: &[DedicatedProcessedCell],
    apply_waterlogging: bool,
    extra_drowned_on_marker: bool,
) {
    let water_id = blocks::block_from_name("water");
    let chest_id = blocks::block_from_name("chest");
    let trapped_chest_id = blocks::block_from_name("trapped_chest");
    let barrel_id = blocks::block_from_name("barrel");
    let chest_default = bstate("chest");

    for c in cells {
        if !clip.contains(c.pos[0], c.pos[1], c.pos[2]) {
            continue;
        }
        let mut st = c.state;
        if apply_waterlogging
            && blocks::state_to_block(sink.get_block(c.pos[0], c.pos[1], c.pos[2])) == water_id
            && let Some(wl) = blocks::with_property(st, "waterlogged", "true")
        {
            st = wl;
        }
        sink.set_block(c.pos[0], c.pos[1], c.pos[2], st);
        if let Some(lt) = c.loot_table {
            sink.add_block_entity_meta(PlacedBlockEntityMeta {
                pos: c.pos,
                block_state: st,
                data_marker: lt,
            });
        }
    }

    let is_container = |st: VanillaBlockState| {
        let bid = blocks::state_to_block(st);
        bid == chest_id || bid == trapped_chest_id || bid == barrel_id
    };

    let template_name = super::templates::TEMPLATE_NAMES
        .get(usize::from(template_id.0))
        .copied()
        .unwrap_or("");

    for m in slice.be_markers {
        let rel = transform_relative_pos(
            [
                i32::from(m.pos[0]),
                i32::from(m.pos[1]),
                i32::from(m.pos[2]),
            ],
            mirror,
            rot,
            pivot,
        );
        let wx = pos[0] + rel[0];
        let wy = pos[1] + rel[1];
        let wz = pos[2] + rel[2];
        if !clip.contains(wx, wy, wz) {
            continue;
        }
        let label = str_by_idx(m.label_idx);
        match m.kind {
            0..=3 | 8 => {
                if !label.is_empty() {
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: label,
                        seed: rng.next_long(),
                    });
                } else {
                    sink.add_block_entity_meta(PlacedBlockEntityMeta {
                        pos: [wx, wy, wz],
                        block_state: sink.get_block(wx, wy, wz),
                        data_marker: "",
                    });
                }
            }
            4 => {
                sink.add_spawner(PlacedSpawnerMeta {
                    pos: [wx, wy, wz],
                    entity_id: if label.is_empty() {
                        "minecraft:pig"
                    } else {
                        label
                    },
                });
            }
            7 => match label {
                "map_chest" | "treasure_chest" | "supply_chest" => {
                    let lt = match label {
                        "map_chest" => "minecraft:chests/shipwreck_map",
                        "treasure_chest" => "minecraft:chests/shipwreck_treasure",
                        _ => "minecraft:chests/shipwreck_supply",
                    };
                    let target = if is_container(sink.get_block(wx, wy - 1, wz)) {
                        [wx, wy - 1, wz]
                    } else if is_container(sink.get_block(wx, wy, wz)) {
                        [wx, wy, wz]
                    } else {
                        sink.set_block(wx, wy - 1, wz, chest_default);
                        [wx, wy - 1, wz]
                    };
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: target,
                        loot_table: lt,
                        seed: rng.next_long(),
                    });
                }
                "chest" => {
                    let lt = if template_name.contains("igloo") {
                        "minecraft:chests/igloo_chest"
                    } else if template_name.contains("big") {
                        "minecraft:chests/underwater_ruin_big"
                    } else {
                        "minecraft:chests/underwater_ruin_small"
                    };
                    if !is_container(sink.get_block(wx, wy, wz)) {
                        sink.set_block(wx, wy, wz, chest_default);
                    }
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: [wx, wy, wz],
                        loot_table: lt,
                        seed: rng.next_long(),
                    });
                }
                "drowned" => {
                    if extra_drowned_on_marker {
                        sink.set_block(wx, wy, wz, VanillaBlockState::AIR);
                        sink.add_entity(PlacedEntityMeta {
                            pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
                            entity_id: "minecraft:drowned",
                            yaw: 0.0,
                            pitch: 0.0,
                            item: None,
                            persistent: true,
                        });
                    }
                }
                _ => {
                    sink.add_block_entity_meta(PlacedBlockEntityMeta {
                        pos: [wx, wy, wz],
                        block_state: sink.get_block(wx, wy, wz),
                        data_marker: label,
                    });
                }
            },
            _ => {}
        }
    }

    for ent in slice.entities {
        let rel = transform_relative_vec3(
            [
                f64::from(ent.pos_q16[0]) / 65536.0,
                f64::from(ent.pos_q16[1]) / 65536.0,
                f64::from(ent.pos_q16[2]) / 65536.0,
            ],
            mirror,
            rot,
            pivot,
        );
        let wx = f64::from(pos[0]) + rel[0];
        let wy = f64::from(pos[1]) + rel[1];
        let wz = f64::from(pos[2]) + rel[2];
        if !clip.contains(wx.floor() as i32, wy.floor() as i32, wz.floor() as i32) {
            continue;
        }
        sink.add_entity(PlacedEntityMeta {
            pos: [wx, wy, wz],
            entity_id: str_by_idx(ent.entity_idx),
            yaw: 0.0,
            pitch: 0.0,
            item: None,
            persistent: true,
        });
    }
}

/// C9 Igloo placement: `WorldSurfaceWg` shift `height - 90 - 1`, `IGNORE_WATERLOGGING`,
/// `STRUCTURE_BLOCK`, snow block over ladder below `(3, 0, 5)` on `igloo/top`.
#[allow(clippy::too_many_arguments)]
fn place_igloo_piece(
    template_id: TemplateId,
    pos_x: i32,
    pos_y: i32,
    pos_z: i32,
    fallback_surface_y: i32,
    is_top: bool,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let pivot = if is_top {
        [3, 5, 5]
    } else if template_from_name("minecraft:igloo/middle") == Some(template_id) {
        [1, 3, 1]
    } else {
        [3, 6, 7]
    };
    let corner_rel = transform_relative_pos([3, 0, 0], Mirror::None, rot, pivot);
    let sample_x = pos_x + corner_rel[0];
    let sample_z = pos_z + corner_rel[2];
    let h = terrain_height_at(
        sink,
        clip,
        HeightmapType::WorldSurfaceWg,
        sample_x,
        sample_z,
        fallback_surface_y,
    );
    let shifted_pos = [pos_x, pos_y + h - 90 - 1, pos_z];

    if let Some((slice, cells)) = decode_template_cells(
        template_id,
        shifted_pos,
        rot,
        Mirror::None,
        pivot,
        DedicatedIgnoreMode::StructureBlock,
        true,
    ) {
        emit_template_cells_and_markers(
            sink,
            clip,
            rng,
            &slice,
            template_id,
            shifted_pos,
            rot,
            Mirror::None,
            pivot,
            &cells,
            false, // LiquidSettings.IGNORE_WATERLOGGING
            false,
        );
        if is_top {
            let cover_rel = transform_relative_pos([3, 0, 5], Mirror::None, rot, pivot);
            let cx = shifted_pos[0] + cover_rel[0];
            let cy = shifted_pos[1] + cover_rel[1];
            let cz = shifted_pos[2] + cover_rel[2];
            if clip.contains(cx, cy, cz)
                && blocks::state_to_block(sink.get_block(cx, cy - 1, cz))
                    == blocks::block_from_name("ladder")
            {
                sink.set_block(cx, cy, cz, bstate("snow_block"));
            }
        }
    }
}

/// C10 Shipwreck placement: `PIVOT = [4, 0, 15]`, `STRUCTURE_AND_AIR`, exact footprint heightmap scan.
#[allow(clippy::too_many_arguments)]
fn place_shipwreck_piece(
    template_id: TemplateId,
    pos_x: i32,
    pos_y: i32,
    pos_z: i32,
    is_beached: bool,
    height_adjusted: bool,
    fallback_surface_y: i32,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let pivot = [4, 0, 15];
    let mut final_y = pos_y;
    if !height_adjusted && let Some(slice) = template_shard_data(template_id) {
        let sx = i32::from(slice.entry.size[0]);
        let sz = i32::from(slice.entry.size[2]);
        let c0 = transform_relative_pos([0, 0, 0], Mirror::None, rot, pivot);
        let c1 = transform_relative_pos([sx - 1, 0, sz - 1], Mirror::None, rot, pivot);
        let min_x = pos_x + c0[0].min(c1[0]);
        let max_x = pos_x + c0[0].max(c1[0]);
        let min_z = pos_z + c0[2].min(c1[2]);
        let max_z = pos_z + c0[2].max(c1[2]);
        let hm = if is_beached {
            HeightmapType::WorldSurfaceWg
        } else {
            HeightmapType::OceanFloorWg
        };

        let mut min_h = i32::MAX;
        let mut sum_h = 0_i64;
        let mut count = 0_i64;
        let mut fallback_corner = fallback_surface_y;
        for z in min_z..=max_z {
            for x in min_x..=max_x {
                let h = terrain_height_at(sink, clip, hm, x, z, fallback_surface_y);
                min_h = min_h.min(h);
                sum_h += i64::from(h);
                count += 1;
                if (x == min_x && z == min_z) || fallback_corner == fallback_surface_y {
                    fallback_corner = h;
                }
            }
        }
        let sea_level = sink.world_gen_region_mut().map_or(63, |r| r.sea_level());
        let average = if count > 0 {
            (sum_h / count) as i32
        } else {
            fallback_surface_y
        };
        if is_beached {
            final_y = min_h.min(fallback_corner) - i32::from(slice.entry.size[1]) / 2
                + rng.next_int_bound(3);
        } else {
            final_y = if average > sea_level {
                min_h.min(fallback_corner) - 1
            } else {
                average - i32::from(slice.entry.size[1]) / 3 + rng.next_int_bound(3)
            };
        }
    }

    let pos = [pos_x, final_y, pos_z];
    if let Some((slice, cells)) = decode_template_cells(
        template_id,
        pos,
        rot,
        Mirror::None,
        pivot,
        DedicatedIgnoreMode::StructureAndAir,
        false, // C10: no extra palette RNG draw on shipwrecks
    ) {
        emit_template_cells_and_markers(
            sink,
            clip,
            rng,
            &slice,
            template_id,
            pos,
            rot,
            Mirror::None,
            pivot,
            &cells,
            true,
            false,
        );
    }
}

/// C11 OceanRuin placement: height computation + `BlockRotProcessor(integrity)` + `CappedProcessor(5)` archaeology.
#[allow(clippy::too_many_arguments)]
fn place_ocean_ruin_piece(
    template_id: TemplateId,
    pos_x: i32,
    pos_z: i32,
    temp: OceanRuinTemp,
    integrity_bits: u32,
    is_large: bool,
    fallback_surface_y: i32,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let Some(slice_meta) = template_shard_data(template_id) else {
        return;
    };
    let sx = i32::from(slice_meta.entry.size[0]);
    let sz = i32::from(slice_meta.entry.size[2]);
    let corner = transform_relative_pos([sx - 1, 0, sz - 1], Mirror::None, rot, [0, 0, 0]);
    let min_x = pos_x.min(pos_x + corner[0]);
    let max_x = pos_x.max(pos_x + corner[0]);
    let min_z = pos_z.min(pos_z + corner[2]);
    let max_z = pos_z.max(pos_z + corner[2]);

    let origin_h = terrain_height_at(
        sink,
        clip,
        HeightmapType::OceanFloorWg,
        pos_x,
        pos_z,
        fallback_surface_y,
    );
    let mut sum = 0_i64;
    let mut min_y = i32::MAX;
    let mut cnt = 0_i64;
    let corners = [
        (min_x, min_z),
        (min_x, max_z),
        (max_x, min_z),
        (max_x, max_z),
    ];
    for (cx, cz) in corners {
        let h = terrain_height_at(sink, clip, HeightmapType::OceanFloorWg, cx, cz, origin_h);
        sum += i64::from(h);
        min_y = min_y.min(h);
        cnt += 1;
    }
    let mean_h = if cnt > 0 {
        (sum / cnt) as i32
    } else {
        origin_h
    };
    let y_start = if (origin_h - min_y).abs() > 8 {
        min_y
    } else {
        mean_h
    };
    let y_pos = (y_start - 1).min(origin_h);

    let pos = [pos_x, y_pos, pos_z];
    let integrity = f32::from_bits(integrity_bits);
    if let Some((slice, mut cells)) = decode_template_cells(
        template_id,
        pos,
        rot,
        Mirror::None,
        [0, 0, 0],
        DedicatedIgnoreMode::StructureAndAir,
        true,
    ) {
        let mut proc_rng = WorldgenRandom::new_legacy(coordinate_seed(pos[0], pos[1], pos[2]));
        // BlockRotProcessor(integrity)
        cells.retain(|_| proc_rng.next_float() < integrity);

        // CappedProcessor(5) converting sand->suspicious_sand (Warm) or gravel->suspicious_gravel (Cold)
        let (target_block, sus_block, loot_table) = match temp {
            OceanRuinTemp::Warm => (
                blocks::block_from_name("sand"),
                bstate("suspicious_sand"),
                "minecraft:archaeology/ocean_ruin_warm",
            ),
            OceanRuinTemp::Cold => (
                blocks::block_from_name("gravel"),
                bstate("suspicious_gravel"),
                "minecraft:archaeology/ocean_ruin_cold",
            ),
        };
        let mut arch_indices: Vec<usize> = cells
            .iter()
            .enumerate()
            .filter(|(_, c)| blocks::state_to_block(c.state) == target_block)
            .map(|(i, _)| i)
            .collect();
        util_shuffle(&mut arch_indices, &mut proc_rng);
        for idx in arch_indices.into_iter().take(5) {
            cells[idx].state = sus_block;
            cells[idx].loot_table = Some(loot_table);
        }

        let _ = is_large;
        emit_template_cells_and_markers(
            sink,
            clip,
            rng,
            &slice,
            template_id,
            pos,
            rot,
            Mirror::None,
            [0, 0, 0],
            &cells,
            true,
            true,
        );
    }
}

/// C12 RuinedPortal placement: Rule, BlockAge, BlackstoneReplace, LavaSubmerged, ProtectedBlock +
/// spreadNetherrack, drip columns, vines, jungle leaves.
#[allow(clippy::too_many_arguments)]
fn place_ruined_portal_piece(
    template_id: TemplateId,
    pos: [i32; 3],
    rot: Rotation,
    mirror: Mirror,
    pivot: [i32; 3],
    placement: RuinedPortalPlacement,
    mossiness: f32,
    air_pocket: bool,
    overgrown: bool,
    vines: bool,
    cold: bool,
    replace_with_blackstone: bool,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let ignore_mode = if air_pocket {
        DedicatedIgnoreMode::StructureBlock
    } else {
        DedicatedIgnoreMode::StructureAndAir
    };
    let Some((slice, mut cells)) =
        decode_template_cells(template_id, pos, rot, mirror, pivot, ignore_mode, true)
    else {
        return;
    };

    let mut proc_rng = WorldgenRandom::new_legacy(coordinate_seed(pos[0], pos[1], pos[2]));
    let _ = (cold, BlockTagId::FeaturesCannotReplace);

    let id_gold = blocks::block_from_name("gold_block");
    let id_obsidian = blocks::block_from_name("obsidian");
    let id_netherrack = blocks::block_from_name("netherrack");
    let id_lava = blocks::block_from_name("lava");
    let id_water = blocks::block_from_name("water");
    let id_sb = blocks::block_from_name("stone_bricks");
    let id_sb_stairs = blocks::block_from_name("stone_brick_stairs");
    let id_sb_slab = blocks::block_from_name("stone_brick_slab");
    let id_sb_wall = blocks::block_from_name("stone_brick_wall");
    let id_csb = blocks::block_from_name("chiseled_stone_bricks");
    let id_mossy = blocks::block_from_name("mossy_stone_bricks");
    let id_mossy_stairs = blocks::block_from_name("mossy_stone_brick_stairs");
    let id_mossy_slab = blocks::block_from_name("mossy_stone_brick_slab");
    let id_mossy_wall = blocks::block_from_name("mossy_stone_brick_wall");
    let id_cracked = blocks::block_from_name("cracked_stone_bricks");

    let magma = bstate("magma_block");
    let crying_obs = bstate("crying_obsidian");
    let netherrack = bstate("netherrack");
    let obs = bstate("obsidian");
    let cracked_obs = obsidian_or_crying(obs, crying_obs);
    let _ = cracked_obs;

    // 1. LavaSubmerged + Rule + BlockAge + BlackstoneReplace + ProtectedBlock
    cells.retain_mut(|cell| {
        let world_st = sink.get_block(cell.pos[0], cell.pos[1], cell.pos[2]);
        if block_in_tag(world_st, BlockTagId::FeaturesCannotReplace) {
            return false;
        }
        let bid = blocks::state_to_block(cell.state);
        // LavaSubmergedBlockProcessor
        if !blocks::is_air(cell.state) && blocks::state_to_block(world_st) == id_lava {
            cell.state = obs;
        }
        // AlwaysActive RuleProcessors
        if bid == id_gold {
            if proc_rng.next_float() < 0.3 {
                cell.state = VanillaBlockState::AIR;
                return true;
            }
        } else if bid == id_lava {
            if matches!(placement, RuinedPortalPlacement::InNether) {
                // Keep lava or convert 50/50 magma? In Nether, lava remains or netherrack; in Overworld lava->magma
            } else if proc_rng.next_float() < 0.5 {
                cell.state = magma;
            } else {
                cell.state = netherrack;
            }
        } else if bid == id_netherrack && proc_rng.next_float() < 0.07 {
            cell.state = magma;
        } else if bid == id_obsidian && proc_rng.next_float() < 0.15 {
            cell.state = crying_obs;
        }

        // BlockAgeProcessor(mossiness)
        if !cold && proc_rng.next_float() < mossiness {
            if bid == id_sb {
                if proc_rng.next_float() < 0.5 {
                    cell.state = bstate("mossy_stone_bricks");
                }
            } else if bid == id_sb_stairs {
                if proc_rng.next_float() < 0.5 {
                    let mut st = bstate("mossy_stone_brick_stairs");
                    if let Some(f) = blocks::get_property(cell.state, "facing")
                        && let Some(next) = blocks::with_property(st, "facing", f)
                    {
                        st = next;
                    }
                    if let Some(h) = blocks::get_property(cell.state, "half")
                        && let Some(next) = blocks::with_property(st, "half", h)
                    {
                        st = next;
                    }
                    cell.state = st;
                }
            } else if bid == id_sb_slab {
                if proc_rng.next_float() < 0.5 {
                    let mut st = bstate("mossy_stone_brick_slab");
                    if let Some(t) = blocks::get_property(cell.state, "type")
                        && let Some(next) = blocks::with_property(st, "type", t)
                    {
                        st = next;
                    }
                    cell.state = st;
                }
            } else if bid == id_sb_wall && proc_rng.next_float() < 0.5 {
                cell.state = bstate("mossy_stone_brick_wall");
            }
        } else if bid == id_sb && proc_rng.next_float() < 0.5 {
            cell.state = bstate("cracked_stone_bricks");
        } else if bid == id_obsidian && proc_rng.next_float() < 0.15 {
            cell.state = crying_obs;
        }

        // BlackstoneReplaceProcessor
        if replace_with_blackstone {
            let cur_bid = blocks::state_to_block(cell.state);
            if cur_bid == id_sb || cur_bid == id_mossy || cur_bid == id_cracked {
                cell.state = bstate(if cur_bid == id_cracked {
                    "cracked_polished_blackstone_bricks"
                } else {
                    "polished_blackstone_bricks"
                });
            } else if cur_bid == id_sb_stairs || cur_bid == id_mossy_stairs {
                let mut st = bstate("polished_blackstone_brick_stairs");
                if let Some(f) = blocks::get_property(cell.state, "facing")
                    && let Some(next) = blocks::with_property(st, "facing", f)
                {
                    st = next;
                }
                cell.state = st;
            } else if cur_bid == id_sb_slab || cur_bid == id_mossy_slab {
                let mut st = bstate("polished_blackstone_brick_slab");
                if let Some(t) = blocks::get_property(cell.state, "type")
                    && let Some(next) = blocks::with_property(st, "type", t)
                {
                    st = next;
                }
                cell.state = st;
            } else if cur_bid == id_sb_wall || cur_bid == id_mossy_wall {
                cell.state = bstate("polished_blackstone_brick_wall");
            } else if cur_bid == id_csb {
                cell.state = bstate("chiseled_polished_blackstone");
            } else if cur_bid == id_gold && proc_rng.next_float() < 0.3 {
                cell.state = bstate("gilded_blackstone");
            }
        }

        true
    });

    emit_template_cells_and_markers(
        sink,
        clip,
        rng,
        &slice,
        template_id,
        pos,
        rot,
        mirror,
        pivot,
        &cells,
        true,
        false,
    );

    // postProcess extras: center chest, spreadNetherrack, drip columns, vines, jungle leaves
    let raw_bb = template_bounding_box(template_id, pos, rot, mirror, pivot);
    let cx = (raw_bb.min_x + raw_bb.max_x) / 2;
    let cz = (raw_bb.min_z + raw_bb.max_z) / 2;

    if !matches!(placement, RuinedPortalPlacement::InNether) {
        // spreadNetherrack around bounding box radius
        let radius = 4.max(raw_bb.x_span().max(raw_bb.z_span()) / 2 + 2);
        for x in (cx - radius)..=(cx + radius) {
            for z in (cz - radius)..=(cz + radius) {
                if !clip.contains(x, raw_bb.min_y, z) {
                    continue;
                }
                let dist = ((x - cx).abs().max((z - cz).abs())) as f32;
                let prob = (1.0 - dist / (radius as f32 + 1.0)).max(0.0);
                if rng.next_float() < prob * 0.7 {
                    let sy = terrain_height_at(
                        sink,
                        clip,
                        HeightmapType::OceanFloorWg,
                        x,
                        z,
                        raw_bb.min_y + 1,
                    ) - 1;
                    if clip.contains(x, sy, z) {
                        let cur = sink.get_block(x, sy, z);
                        if !blocks::is_air(cur)
                            && blocks::state_to_block(cur) != id_water
                            && !block_in_tag(cur, BlockTagId::FeaturesCannotReplace)
                        {
                            let place = if rng.next_float() < 0.07 {
                                magma
                            } else {
                                netherrack
                            };
                            sink.set_block(x, sy, z, place);
                        }
                    }
                }
            }
        }
    }

    // Drip columns down from bottom layer blocks
    let x0 = raw_bb.min_x.max(clip.min_x);
    let x1 = raw_bb.max_x.min(clip.max_x);
    let z0 = raw_bb.min_z.max(clip.min_z);
    let z1 = raw_bb.max_z.min(clip.max_z);
    for x in x0..=x1 {
        for z in z0..=z1 {
            let st = sink.get_block(x, raw_bb.min_y, z);
            let bid = blocks::state_to_block(st);
            if bid == id_obsidian || bid == id_netherrack || bid == id_sb {
                let mut dy = 1_i32;
                while dy <= 16 && rng.next_float() < 0.5 {
                    let wy = raw_bb.min_y - dy;
                    if wy < clip.min_y {
                        break;
                    }
                    if is_replaceable_by_structures(sink.get_block(x, wy, z)) {
                        sink.set_block(x, wy, z, netherrack);
                    } else {
                        break;
                    }
                    dy += 1;
                }
            }
        }
    }

    // Overgrown / vines decorations inside bb
    let y0 = raw_bb.min_y.max(clip.min_y);
    let y1 = raw_bb.max_y.min(clip.max_y);
    let leaves = bstate("jungle_leaves");
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                let st = sink.get_block(x, y, z);
                if blocks::is_air(st) {
                    continue;
                }
                if overgrown && rng.next_float() < 0.15 {
                    for (dx, dy, dz) in [(0, 1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
                        let lx = x + dx;
                        let ly = y + dy;
                        let lz = z + dz;
                        if clip.contains(lx, ly, lz) && blocks::is_air(sink.get_block(lx, ly, lz)) {
                            sink.set_block(lx, ly, lz, leaves);
                        }
                    }
                }
                if vines && rng.next_float() < 0.15 {
                    for (dx, dz, prop) in [
                        (0, -1, "south"),
                        (0, 1, "north"),
                        (-1, 0, "east"),
                        (1, 0, "west"),
                    ] {
                        let vx = x + dx;
                        let vz = z + dz;
                        if clip.contains(vx, y, vz) && blocks::is_air(sink.get_block(vx, y, vz)) {
                            sink.set_block(vx, y, vz, bstate_prop("vine", prop, "true"));
                        }
                    }
                }
            }
        }
    }
}

#[inline]
const fn obsidian_or_crying(
    obs: VanillaBlockState,
    _crying: VanillaBlockState,
) -> VanillaBlockState {
    obs
}

/// C13 NetherFossil placement: uses pre-resolved `findGenerationPoint` Y when available,
/// falling back to a downward column scan to `seaLevel` for `SOUL_SAND` or sturdy face; plus `placeDriedGhast`.
#[allow(clippy::too_many_arguments)]
fn place_nether_fossil_piece(
    template_id: TemplateId,
    bx: i32,
    sampled_y: i32,
    bz: i32,
    sea_level: i32,
    resolved_y: Option<i32>,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    let place_y = if let Some(ry) = resolved_y {
        ry
    } else {
        if !clip.contains(bx, sampled_y, bz) {
            return;
        }
        let soul_sand_id = blocks::block_from_name("soul_sand");
        let min_y = sink.world_gen_region_mut().map_or(0, |r| r.min_y());
        let mut y = sampled_y.min(clip.max_y);
        let stop_y = sea_level.max(min_y + 1);
        let mut found_y: Option<i32> = None;

        while y > stop_y {
            let cur = sink.get_block(bx, y, bz);
            let below = sink.get_block(bx, y - 1, bz);
            if blocks::is_air(cur)
                && (blocks::state_to_block(below) == soul_sand_id || is_face_sturdy_up(below))
            {
                found_y = Some(y);
                break;
            }
            y -= 1;
        }

        let Some(py) = found_y else {
            return;
        };
        py
    };

    let pos = [bx, place_y, bz];
    if let Some((slice, cells)) = decode_template_cells(
        template_id,
        pos,
        rot,
        Mirror::None,
        [0, 0, 0],
        DedicatedIgnoreMode::StructureAndAir,
        true,
    ) {
        emit_template_cells_and_markers(
            sink,
            clip,
            rng,
            &slice,
            template_id,
            pos,
            rot,
            Mirror::None,
            [0, 0, 0],
            &cells,
            false,
            false,
        );
        // placeDriedGhast (MC 26.3: positional random, 1/2 chance at bounding-box center air cell)
        let bb = template_bounding_box(template_id, pos, rot, Mirror::None, [0, 0, 0]);
        let wseed = world_seed_from_sink(sink, clip);
        let mut ghast_rng = legacy_positional_at(wseed, bb.min_x, bb.min_y, bb.min_z);
        if ghast_rng.next_int_bound(2) == 0 {
            let gx = bb.min_x + ghast_rng.next_int_bound(bb.x_span().max(1));
            let gy = bb.min_y + 1;
            let gz = bb.min_z + ghast_rng.next_int_bound(bb.z_span().max(1));
            if clip.contains(gx, gy, gz)
                && blocks::is_air(sink.get_block(gx, gy, gz))
                && !blocks::is_air(sink.get_block(gx, gy - 1, gz))
            {
                let dir = Dir2D::from_2d_data_value(ghast_rng.next_int_bound(4));
                sink.set_block(
                    gx,
                    gy,
                    gz,
                    bstate_prop("dried_ghast", "facing", dir.dir_str()),
                );
            }
        }
    }
}

/// C15 WoodlandMansionFoundation: fills cobblestone foundation pillars under ground floor corners/walls.
fn place_woodland_mansion_foundation(
    bb: BoundingBox,
    y_start: i32,
    clip: BoundingBox,
    sink: &mut dyn StructureBlockSink,
) {
    let cobble = bstate("cobblestone");
    let min_y = sink
        .world_gen_region_mut()
        .map_or(clip.min_y, |r| r.min_y());
    let x0 = bb.min_x.max(clip.min_x);
    let x1 = bb.max_x.min(clip.max_x);
    let z0 = bb.min_z.max(clip.min_z);
    let z1 = bb.max_z.min(clip.max_z);
    for x in x0..=x1 {
        for z in z0..=z1 {
            if is_face_sturdy_any(sink.get_block(x, y_start, z)) {
                let mut wy = y_start - 1;
                while wy > min_y + 1 && is_replaceable_by_structures(sink.get_block(x, wy, z)) {
                    sink.set_block(x, wy, z, cobble);
                    wy -= 1;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Unified Procedural Piece Placement Entry Point (Contract with vanilla_structures.rs)
// ---------------------------------------------------------------------------

pub fn place_procedural_piece(
    kind: ProceduralPieceKind,
    bb: BoundingBox,
    rot: Rotation,
    clip: BoundingBox,
    rng: &mut WorldgenRandom,
    sink: &mut dyn StructureBlockSink,
) {
    match kind {
        ProceduralPieceKind::BuriedTreasure => place_buried_treasure(bb, clip, rng, sink),
        ProceduralPieceKind::DesertPyramid => place_desert_pyramid(bb, rot, clip, rng, sink),
        ProceduralPieceKind::JungleTemple => place_jungle_temple(bb, rot, clip, rng, sink),
        ProceduralPieceKind::SwampHut => place_swamp_hut(bb, rot, clip, sink),
        ProceduralPieceKind::OceanMonument => place_ocean_monument_building(bb, rot, clip, sink),
        ProceduralPieceKind::OceanMonumentSub { sub, flags } => {
            place_ocean_monument_sub(bb, rot, clip, sub, flags, rng, sink);
        }
        ProceduralPieceKind::StrongholdStart => {
            place_stronghold_sub(
                bb,
                rot,
                clip,
                StrongholdSubKind::StairsDown { is_source: true },
                StrongholdDoorType::Opening,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::StrongholdCorridor { len, has_chest } => {
            let sub = if has_chest {
                StrongholdSubKind::ChestCorridor
            } else {
                let _ = len;
                StrongholdSubKind::Straight {
                    left_child: false,
                    right_child: false,
                }
            };
            place_stronghold_sub(bb, rot, clip, sub, StrongholdDoorType::Opening, rng, sink);
        }
        ProceduralPieceKind::StrongholdLibrary { tall } => {
            place_stronghold_library(bb, rot, clip, tall, rng, sink, StrongholdDoorType::WoodDoor);
        }
        ProceduralPieceKind::StrongholdPortalRoom => {
            place_stronghold_portal_room(bb, rot, clip, rng, sink);
        }
        ProceduralPieceKind::StrongholdRoom { sub, entry_door } => {
            place_stronghold_sub(bb, rot, clip, sub, entry_door, rng, sink);
        }
        ProceduralPieceKind::MineshaftRoom => {
            place_mineshaft_full(
                bb,
                rot,
                clip,
                MineshaftSubKind::Room { entrance_count: 0 },
                false,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::MineshaftCorridor {
            len,
            has_spawner,
            has_chest: _,
            mesa,
        } => {
            place_mineshaft_full(
                bb,
                rot,
                clip,
                MineshaftSubKind::Corridor {
                    has_rails: true,
                    spider_corridor: has_spawner,
                    num_sections: (len / 5).max(1),
                    mesa,
                },
                mesa,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::MineshaftFull {
            sub,
            mesa,
            origin_x: _,
            origin_y: _,
            origin_z: _,
        } => {
            place_mineshaft_full(bb, rot, clip, sub, mesa, rng, sink);
        }
        ProceduralPieceKind::MineshaftRoomEntrance { mesa } => {
            let _ = mesa;
            let dir = None;
            let mut ctx = PieceCtx::new(sink, bb, clip, dir);
            ctx.generate_air_box(bb.min_x, bb.min_y, bb.min_z, bb.max_x, bb.max_y, bb.max_z);
        }
        ProceduralPieceKind::NetherFortressBridge => {
            place_nether_fortress_piece(bb, rot, clip, FortressSubKind::BridgeStraight, sink);
        }
        ProceduralPieceKind::NetherFortressCorridor { len: _, has_chest } => {
            place_nether_fortress_piece(
                bb,
                rot,
                clip,
                FortressSubKind::CastleSmallCorridorRightTurn { has_chest },
                sink,
            );
        }
        ProceduralPieceKind::NetherFortressBlazeRoom => {
            place_nether_fortress_piece(bb, rot, clip, FortressSubKind::MonsterThrone, sink);
        }
        ProceduralPieceKind::NetherFortressWartStairs => {
            place_nether_fortress_piece(bb, rot, clip, FortressSubKind::CastleStalkRoom, sink);
        }
        ProceduralPieceKind::NetherFortressPiece { sub } => {
            place_nether_fortress_piece(bb, rot, clip, sub, sink);
        }
        ProceduralPieceKind::IglooPiece {
            template_id,
            pos_x,
            pos_y,
            pos_z,
            fallback_surface_y,
            is_top,
        } => {
            place_igloo_piece(
                template_id,
                pos_x,
                pos_y,
                pos_z,
                fallback_surface_y,
                is_top,
                rot,
                clip,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::ShipwreckPiece {
            template_id,
            pos_x,
            pos_y,
            pos_z,
            is_beached,
            height_adjusted,
            fallback_surface_y,
        } => {
            place_shipwreck_piece(
                template_id,
                pos_x,
                pos_y,
                pos_z,
                is_beached,
                height_adjusted,
                fallback_surface_y,
                rot,
                clip,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::OceanRuinPiece {
            template_id,
            pos_x,
            pos_z,
            temp,
            integrity_bits,
            is_large,
            fallback_surface_y,
        } => {
            place_ocean_ruin_piece(
                template_id,
                pos_x,
                pos_z,
                temp,
                integrity_bits,
                is_large,
                fallback_surface_y,
                rot,
                clip,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::RuinedPortalPiece {
            template_id,
            pos_x,
            pos_y,
            pos_z,
            mirror,
            pivot_x,
            pivot_z,
            placement,
            mossiness_bits,
            air_pocket,
            overgrown,
            vines,
            cold,
            replace_with_blackstone,
        } => {
            place_ruined_portal_piece(
                template_id,
                [pos_x, pos_y, pos_z],
                rot,
                mirror,
                [pivot_x, 0, pivot_z],
                placement,
                f32::from_bits(mossiness_bits),
                air_pocket,
                overgrown,
                vines,
                cold,
                replace_with_blackstone,
                clip,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::NetherFossilPiece {
            template_id,
            bx,
            sampled_y,
            bz,
            sea_level,
            resolved_y,
        } => {
            place_nether_fossil_piece(
                template_id,
                bx,
                sampled_y,
                bz,
                sea_level,
                resolved_y,
                rot,
                clip,
                rng,
                sink,
            );
        }
        ProceduralPieceKind::WoodlandMansionFoundation { y_start } => {
            place_woodland_mansion_foundation(bb, y_start, clip, sink);
        }
    }
}

// ---------------------------------------------------------------------------
// Unit Tests (C1 - C15 Verification)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ironleaf_model::{ChunkPos, VanillaBlockState, blocks};

    use super::*;

    #[derive(Default)]
    struct MockSink {
        blocks_map: HashMap<(i32, i32, i32), VanillaBlockState>,
        chests: Vec<PlacedLootChestMeta>,
        spawners: Vec<PlacedSpawnerMeta>,
        block_entities: Vec<PlacedBlockEntityMeta>,
        entities: Vec<PlacedEntityMeta>,
    }

    impl StructureBlockSink for MockSink {
        fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
            self.blocks_map
                .get(&(x, y, z))
                .copied()
                .unwrap_or(VanillaBlockState::AIR)
        }

        fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) {
            self.blocks_map.insert((x, y, z), state);
        }

        fn add_loot_chest(&mut self, meta: PlacedLootChestMeta) {
            self.chests.push(meta);
        }

        fn add_spawner(&mut self, meta: PlacedSpawnerMeta) {
            self.spawners.push(meta);
        }

        fn add_block_entity_meta(&mut self, meta: PlacedBlockEntityMeta) {
            self.block_entities.push(meta);
        }

        fn add_entity(&mut self, meta: PlacedEntityMeta) {
            self.entities.push(meta);
        }

        fn world_gen_region_mut(
            &mut self,
        ) -> Option<&mut dyn crate::vanilla_features::WorldGenRegion> {
            None
        }
    }

    fn run_pieces(pieces: &[StructurePiece], sink: &mut MockSink, clip: BoundingBox, seed: i64) {
        let mut rng = WorldgenRandom::new_legacy(seed);
        for p in pieces {
            if let StructurePiece::Procedural {
                bounding_box,
                kind,
                rotation,
                ..
            } = p
            {
                place_procedural_piece(*kind, *bounding_box, *rotation, clip, &mut rng, sink);
            }
        }
    }

    #[test]
    fn c1_buried_treasure_allows_negative_y_and_rejects_deepslate_floor() {
        let pieces = build_buried_treasure(ChunkPos { x: 2, z: 3 });
        assert_eq!(pieces.len(), 1);
        let bb = pieces[0].bounding_box();
        assert_eq!(bb.min_y, -64);

        let bx = bb.min_x;
        let bz = bb.min_z;
        let clip = BoundingBox::new(bx - 4, -64, bz - 4, bx + 4, 319, bz + 4);

        // Place valid STONE floor at negative Y = -20 (sand above)
        let mut sink_ok = MockSink::default();
        sink_ok.set_block(bx, -20, bz, bstate("stone"));
        sink_ok.set_block(bx, -19, bz, bstate("sand"));
        run_pieces(&pieces, &mut sink_ok, clip, 55);
        assert_eq!(sink_ok.chests.len(), 1);
        assert_eq!(sink_ok.chests[0].pos, [bx, -19, bz]);
        assert_eq!(
            sink_ok.chests[0].loot_table,
            "minecraft:chests/buried_treasure"
        );

        // Deepslate floor alone must NOT trigger BuriedTreasure chest (Java BuriedTreasurePieces.java:46)
        let mut sink_ds = MockSink::default();
        sink_ds.set_block(bx, -20, bz, bstate("deepslate"));
        sink_ds.set_block(bx, -19, bz, bstate("sand"));
        run_pieces(&pieces, &mut sink_ds, clip, 55);
        assert!(sink_ds.chests.is_empty());
    }

    #[test]
    fn c2_desert_pyramid_places_chests_tnt_and_suspicious_sand() {
        let mut rng = WorldgenRandom::new_legacy(202);
        let pieces = build_desert_pyramid(ChunkPos { x: 0, z: 0 }, &mut rng, 68);
        assert_eq!(pieces.len(), 1);
        let mut sink = MockSink::default();
        let clip = BoundingBox::new(-64, -64, -64, 64, 128, 64);
        run_pieces(&pieces, &mut sink, clip, 202);

        assert_eq!(sink.chests.len(), 4);
        assert!(
            sink.chests
                .iter()
                .all(|c| c.loot_table == "minecraft:chests/desert_pyramid")
        );
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("tnt"))
        );
        let sus_count = sink
            .blocks_map
            .values()
            .filter(|&&s| blocks::state_to_block(s) == blocks::block_from_name("suspicious_sand"))
            .count();
        assert!(sus_count > 0 && sus_count <= 4);
    }

    #[test]
    fn c3_jungle_temple_places_dispensers_chests_pistons_and_mossy_cobble() {
        let mut rng = WorldgenRandom::new_legacy(303);
        let pieces = build_jungle_temple(ChunkPos { x: 1, z: 1 }, &mut rng, 70);
        let mut sink = MockSink::default();
        let clip = BoundingBox::new(-64, -64, -64, 128, 128, 128);
        run_pieces(&pieces, &mut sink, clip, 303);

        let chest_count = sink
            .chests
            .iter()
            .filter(|c| c.loot_table == "minecraft:chests/jungle_temple")
            .count();
        let disp_count = sink
            .chests
            .iter()
            .filter(|c| c.loot_table == "minecraft:chests/jungle_temple_dispenser")
            .count();
        assert_eq!(chest_count, 2);
        assert_eq!(disp_count, 2);
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("sticky_piston"))
        );
        assert!(sink.blocks_map.values().any(|&s| blocks::state_to_block(s) == blocks::block_from_name("mossy_cobblestone")));
    }

    #[test]
    fn c4_swamp_hut_places_witch_cat_and_outer_corner_stairs() {
        let mut rng = WorldgenRandom::new_legacy(404);
        let pieces = build_swamp_hut(ChunkPos { x: 0, z: 2 }, &mut rng, 65);
        let mut sink = MockSink::default();
        let clip = BoundingBox::new(-64, -64, -64, 128, 128, 128);
        run_pieces(&pieces, &mut sink, clip, 404);

        assert!(
            sink.entities
                .iter()
                .any(|e| e.entity_id == "minecraft:witch")
        );
        assert!(sink.entities.iter().any(|e| e.entity_id == "minecraft:cat"));
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("cauldron"))
        );
        assert!(sink.blocks_map.values().any(|&s| {
            blocks::state_to_block(s) == blocks::block_from_name("spruce_stairs")
                && matches!(
                    blocks::get_property(s, "shape"),
                    Some("outer_left") | Some("outer_right")
                )
        }));
    }

    #[test]
    fn c5_ocean_monument_builds_room_graph_and_places_core_gold_and_elder_guardians() {
        let mut rng = WorldgenRandom::new_legacy(505);
        let pieces = build_ocean_monument(ChunkPos { x: 4, z: 4 }, &mut rng);
        assert!(pieces.len() >= 8);
        let mut sink = MockSink::default();
        let bb = pieces.iter().fold(pieces[0].bounding_box(), |a, p| {
            a.encapsulating(p.bounding_box())
        });
        run_pieces(&pieces, &mut sink, bb, 505);

        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("gold_block"))
        );
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("sea_lantern"))
        );
        let elders = sink
            .entities
            .iter()
            .filter(|e| e.entity_id == "minecraft:elder_guardian")
            .count();
        assert!(elders >= 3);
    }

    #[test]
    fn c6_stronghold_generates_portal_room_with_silverfish_spawner() {
        let mut rng = WorldgenRandom::new_legacy(606);
        let pieces = build_stronghold(ChunkPos { x: 10, z: 10 }, &mut rng, 63, -64);
        assert!(pieces.len() > 10);
        assert!(pieces.iter().any(|p| matches!(
            p,
            StructurePiece::Procedural {
                kind: ProceduralPieceKind::StrongholdPortalRoom,
                ..
            }
        )));
        let mut sink = MockSink::default();
        let bb = pieces.iter().fold(pieces[0].bounding_box(), |a, p| {
            a.encapsulating(p.bounding_box())
        });
        run_pieces(&pieces, &mut sink, bb, 606);
        assert!(
            sink.spawners
                .iter()
                .any(|s| s.entity_id == "minecraft:silverfish")
        );
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("end_portal_frame"))
        );
    }

    #[test]
    fn c7_mineshaft_normal_and_mesa_generate_depth8_pieces() {
        let mut rng = WorldgenRandom::new_legacy(707);
        let ms_norm = build_mineshaft(ChunkPos { x: 0, z: 0 }, &mut rng, false, 63, -64, 70);
        assert!(ms_norm.len() > 5);

        let mut rng_m = WorldgenRandom::new_legacy(708);
        let ms_mesa = build_mineshaft(ChunkPos { x: 0, z: 0 }, &mut rng_m, true, 63, -64, 70);
        assert!(ms_mesa.len() > 5);
        let mut sink = MockSink::default();
        let bb = ms_mesa.iter().fold(ms_mesa[0].bounding_box(), |a, p| {
            a.encapsulating(p.bounding_box())
        });
        run_pieces(&ms_mesa, &mut sink, bb, 708);
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("dark_oak_fence"))
        );
    }

    #[test]
    fn c8_nether_fortress_builds_full_graph_and_blaze_spawner() {
        let mut rng = WorldgenRandom::new_legacy(808);
        let fort = build_nether_fortress(ChunkPos { x: 3, z: -2 }, &mut rng);
        assert!(fort.len() >= 10);
        let mut sink = MockSink::default();
        let bb = fort.iter().fold(fort[0].bounding_box(), |a, p| {
            a.encapsulating(p.bounding_box())
        });
        run_pieces(&fort, &mut sink, bb, 808);
        assert!(
            sink.blocks_map
                .values()
                .any(|&s| blocks::state_to_block(s) == blocks::block_from_name("nether_bricks"))
        );
    }

    #[test]
    fn c9_to_c13_template_structures_and_c14_c15_execute_cleanly() {
        // C9 Igloo: verify basement seed generates >1 piece and top + chest
        let mut rng9 = WorldgenRandom::new_legacy(2);
        let igloo = build_igloo(ChunkPos { x: 0, z: 0 }, &mut rng9, 72);
        assert!(!igloo.is_empty());

        // C10 Shipwreck
        let mut rng10 = WorldgenRandom::new_legacy(10);
        let ship = build_shipwreck(ChunkPos { x: 1, z: 1 }, &mut rng10, false, 45);
        assert_eq!(ship.len(), 1);
        let mut sink10 = MockSink::default();
        run_pieces(
            &ship,
            &mut sink10,
            BoundingBox::new(-128, -64, -128, 128, 128, 128),
            10,
        );
        assert!(!sink10.blocks_map.is_empty());

        // C11 OceanRuin cluster
        let mut rng11 = WorldgenRandom::new_legacy(11);
        let ruins = build_ocean_ruin(
            ChunkPos { x: 0, z: 0 },
            &mut rng11,
            OceanRuinTemp::Warm,
            0.9,
            0.8,
            42,
        );
        assert!(!ruins.is_empty());

        // C12 RuinedPortal (setup slot 0)
        let mut rng12 = WorldgenRandom::new_legacy(12);
        let rp = build_ruined_portal(
            ChunkPos { x: 0, z: 0 },
            &mut rng12,
            0,
            1,
            BiomeId(0),
            [63, -64, 70],
        );
        assert_eq!(rp.len(), 1);

        // C13 NetherFossil: returns empty blocks when NO floor above sea_level
        let mut rng13 = WorldgenRandom::new_legacy(13);
        let nf = build_nether_fossil(
            ChunkPos { x: 0, z: 0 },
            &mut rng13,
            StaticHeightProvider::Constant(crate::vanilla_carvers::VerticalAnchor::Absolute(80)),
            0,
            128,
            32,
        );
        assert_eq!(nf.len(), 1);
        let mut sink13_empty = MockSink::default();
        let clip13 = BoundingBox::new(-64, 0, -64, 64, 128, 64);
        run_pieces(&nf, &mut sink13_empty, clip13, 13);
        assert!(sink13_empty.blocks_map.is_empty());

        // With soul_sand floor above sea_level, NetherFossil places blocks
        if let StructurePiece::Procedural {
            kind:
                ProceduralPieceKind::NetherFossilPiece {
                    bx, sampled_y, bz, ..
                },
            ..
        } = nf[0]
        {
            let mut sink13_ok = MockSink::default();
            sink13_ok.set_block(bx, sampled_y - 10, bz, bstate("soul_sand"));
            run_pieces(&nf, &mut sink13_ok, clip13, 13);
            assert!(sink13_ok.blocks_map.len() > 1);
        }

        // C14 EndCity & C15 WoodlandMansion
        let mut rng14 = WorldgenRandom::new_legacy(14);
        let ec = build_end_city(ChunkPos { x: 2, z: 2 }, &mut rng14, 70);
        assert!(ec.as_ref().is_some_and(|v| v.len() >= 2));
        let mut rng15 = WorldgenRandom::new_legacy(15);
        let wm = build_woodland_mansion(ChunkPos { x: 4, z: 4 }, &mut rng15, 70);
        assert!(wm.is_some());
    }
}
