//! Clean-room MC 26.3 Nether portals (`PortalShape` & `PortalForcer`),
//! Stronghold 12-frame End portals, End spawn platform, and End gateway travel.

use std::collections::{HashSet, VecDeque};

use ironleaf_model::{
    BlockId, BlockPos, DimensionGeometry, DimensionId, EntityWorldAccess, VanillaBlockState,
    VanillaItemId, WorldAccess, WorldError,
    blocks::{
        self, block_from_name, default_state, get_property, is_air, state_to_block, with_property,
    },
    items::item_from_name,
};

/// Minimum and maximum interior dimensions for Nether portals (`PortalShape.java`).
pub const MIN_PORTAL_WIDTH: i32 = 2;
pub const MAX_PORTAL_WIDTH: i32 = 21;
pub const MIN_PORTAL_HEIGHT: i32 = 3;
pub const MAX_PORTAL_HEIGHT: i32 = 21;

/// Player Nether portal standing time before transfer (`NetherPortalBlock.java`).
pub const NETHER_PORTAL_WAIT_TICKS: u32 = 80;
pub const NETHER_PORTAL_CREATIVE_WAIT_TICKS: u32 = 1;
pub const DEFAULT_PORTAL_COOLDOWN_TICKS: u32 = 300;
pub const END_GATEWAY_COOLDOWN_TICKS: u32 = 40;

/// Horizontal search radii (`PortalForcer.java`).
pub const OVERWORLD_PORTAL_SEARCH_RADIUS: i32 = 128;
pub const NETHER_PORTAL_SEARCH_RADIUS: i32 = 16;

/// Nether build ceiling for portal linking (`DimensionType` logical height 128).
pub const NETHER_PORTAL_MIN_Y: i32 = 0;
pub const NETHER_PORTAL_MAX_Y: i32 = 127;
pub const OVERWORLD_PORTAL_MIN_Y: i32 = -64;
pub const OVERWORLD_PORTAL_MAX_Y: i32 = 319;
pub const WORLD_BORDER_CLAMP: i32 = 29_999_872;

/// `ClientboundRespawnPacket` data-keep bitflags (`Respawn.java`).
pub const DATA_KEPT_ATTRIBUTES: u8 = 0x01;
pub const DATA_KEPT_MODE: u8 = 0x02;
pub const DATA_KEPT_ALL: u8 = 0x03;

/// End dimension arrival spawn coordinates and obsidian platform bounds (`EndPlatformFeature.java`).
pub const END_SPAWN_POS: BlockPos = BlockPos {
    x: 100,
    y: 49,
    z: 0,
};
pub const END_PLATFORM_Y: i32 = 48;
pub const END_PLATFORM_MIN_X: i32 = 98;
pub const END_PLATFORM_MAX_X: i32 = 102;
pub const END_PLATFORM_MIN_Z: i32 = -2;
pub const END_PLATFORM_MAX_Z: i32 = 2;
pub const END_PLATFORM_AIR_TOP_Y: i32 = 51;

/// Minimum radial distance from `(0, 0)` for outer End island gateway exits.
pub const END_OUTER_ISLAND_MIN_RADIUS: i32 = 1_000;
pub const END_OUTER_ISLAND_DEFAULT_RADIUS: f64 = 1_024.0;

/// Vanilla MC 26.3 sound indices (`assets/sounds.json` at `2b0e90a6`).
pub const SOUND_END_PORTAL_FRAME_FILL: u16 = 610;
pub const SOUND_END_PORTAL_SPAWN: u16 = 611;
pub const SOUND_FIRE_CHARGE_USE: u16 = 630;
pub const SOUND_FLINT_AND_STEEL_USE: u16 = 646;
pub const SOUND_PORTAL_AMBIENT: u16 = 1338;
pub const SOUND_PORTAL_TRAVEL: u16 = 1339;
pub const SOUND_PORTAL_TRIGGER: u16 = 1340;

/// Vanilla MC 26.3 level event IDs (`assets/world_event.json` at `2b0e90a6`).
pub const LEVEL_EVENT_SOUND_PORTAL_TRAVEL: u32 = 1032;
pub const LEVEL_EVENT_SOUND_END_PORTAL_SPAWN: u32 = 1038;
pub const LEVEL_EVENT_END_PORTAL_FRAME_FILL: u32 = 1503;

/// Cached canonical block and item IDs for portal operations.
#[derive(Debug, Clone, Copy)]
struct PortalRegistry {
    obsidian: BlockId,
    nether_portal: BlockId,
    fire: BlockId,
    soul_fire: BlockId,
    end_portal_frame: BlockId,
    obsidian_state: VanillaBlockState,
    end_portal_state: VanillaBlockState,
    end_stone_state: VanillaBlockState,
    flint_and_steel: Option<VanillaItemId>,
    fire_charge: Option<VanillaItemId>,
}

impl PortalRegistry {
    fn resolve() -> Result<Self, WorldError> {
        let obsidian = block_from_name("obsidian").ok_or(WorldError::Unavailable)?;
        let nether_portal = block_from_name("nether_portal").ok_or(WorldError::Unavailable)?;
        let fire = block_from_name("fire").ok_or(WorldError::Unavailable)?;
        let soul_fire = block_from_name("soul_fire").ok_or(WorldError::Unavailable)?;
        let end_portal = block_from_name("end_portal").ok_or(WorldError::Unavailable)?;
        let end_portal_frame =
            block_from_name("end_portal_frame").ok_or(WorldError::Unavailable)?;
        let end_stone = block_from_name("end_stone").ok_or(WorldError::Unavailable)?;

        let obsidian_state = default_state(obsidian).ok_or(WorldError::Unavailable)?;
        let end_portal_state = default_state(end_portal).ok_or(WorldError::Unavailable)?;
        let end_stone_state = default_state(end_stone).ok_or(WorldError::Unavailable)?;

        Ok(Self {
            obsidian,
            nether_portal,
            fire,
            soul_fire,
            end_portal_frame,
            obsidian_state,
            end_portal_state,
            end_stone_state,
            flint_and_steel: item_from_name("flint_and_steel"),
            fire_charge: item_from_name("fire_charge"),
        })
    }

    #[inline]
    fn is_frame_block(&self, state: VanillaBlockState) -> bool {
        state_to_block(state) == Some(self.obsidian)
    }

    #[inline]
    fn is_nether_portal(&self, state: VanillaBlockState) -> bool {
        state_to_block(state) == Some(self.nether_portal)
    }

    #[inline]
    fn is_portal_interior_replaceable(&self, state: VanillaBlockState) -> bool {
        if is_air(state) {
            return true;
        }
        matches!(
            state_to_block(state),
            Some(bid) if bid == self.fire || bid == self.soul_fire || bid == self.nether_portal
        )
    }

    fn nether_portal_state(&self, axis: PortalAxis) -> Option<VanillaBlockState> {
        let base = default_state(self.nether_portal)?;
        with_property(base, "axis", axis.as_str())
    }
}

// ---------------------------------------------------------------------------
// 1. Nether Portal Shape (`PortalShape`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortalAxis {
    X,
    Z,
}

impl PortalAxis {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Z => "z",
        }
    }

    #[inline]
    pub fn from_axis_str(value: &str) -> Option<Self> {
        match value {
            "x" => Some(Self::X),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    /// Positive horizontal step along the portal width axis.
    #[inline]
    pub const fn step_right(self, pos: BlockPos, amount: i32) -> BlockPos {
        match self {
            Self::X => BlockPos {
                x: pos.x + amount,
                y: pos.y,
                z: pos.z,
            },
            Self::Z => BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z + amount,
            },
        }
    }

    /// Horizontal step perpendicular to the portal plane.
    #[inline]
    pub const fn step_perp(self, pos: BlockPos, amount: i32) -> BlockPos {
        match self {
            Self::X => BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z + amount,
            },
            Self::Z => BlockPos {
                x: pos.x + amount,
                y: pos.y,
                z: pos.z,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortalShape {
    pub axis: PortalAxis,
    pub bottom_left: BlockPos,
    pub width: i32,
    pub height: i32,
    pub num_portal_blocks: usize,
}

impl PortalShape {
    /// Attempts to find a valid unlit (or partially lit) portal frame containing `pos` along `axis`.
    pub fn find_empty_portal_shape(
        world: &dyn WorldAccess,
        pos: BlockPos,
        axis: PortalAxis,
    ) -> Option<Self> {
        let reg = PortalRegistry::resolve().ok()?;
        let geom = world.geometry();

        // Walk downward to find the obsidian floor beneath the interior column.
        let min_scan_y = (pos.y - MAX_PORTAL_HEIGHT).max(geom.min_y);
        let mut bottom = pos;
        while bottom.y > min_scan_y {
            let below = BlockPos {
                x: bottom.x,
                y: bottom.y - 1,
                z: bottom.z,
            };
            let Ok(below_state) = world.get_block(below) else {
                return None;
            };
            if !reg.is_portal_interior_replaceable(below_state) {
                break;
            }
            bottom = below;
        }

        // Verify the floor block directly below `bottom` is obsidian.
        let floor = BlockPos {
            x: bottom.x,
            y: bottom.y - 1,
            z: bottom.z,
        };
        if !world.get_block(floor).is_ok_and(|s| reg.is_frame_block(s)) {
            return None;
        }

        // Walk left (-step_right) to find the left obsidian frame post.
        let left_dist = Self::distance_to_edge(world, &reg, bottom, axis, -1);
        if !(0..MAX_PORTAL_WIDTH).contains(&left_dist) {
            return None;
        }
        let bottom_left = axis.step_right(bottom, -left_dist);

        // Measure total interior width (+step_right) to the right obsidian frame post.
        let width = Self::distance_to_edge(world, &reg, bottom_left, axis, 1) + 1;
        if !(MIN_PORTAL_WIDTH..=MAX_PORTAL_WIDTH).contains(&width) {
            return None;
        }

        // Measure interior height up to the top obsidian lintel and count existing portal blocks.
        let (height, num_portal_blocks) =
            Self::measure_height_and_count(world, &reg, bottom_left, axis, width)?;

        Some(Self {
            axis,
            bottom_left,
            width,
            height,
            num_portal_blocks,
        })
    }

    /// Checks `PortalAxis::X` then `PortalAxis::Z` at `pos`.
    pub fn find_empty_portal_shape_any_axis(
        world: &dyn WorldAccess,
        pos: BlockPos,
    ) -> Option<Self> {
        Self::find_empty_portal_shape(world, pos, PortalAxis::X)
            .or_else(|| Self::find_empty_portal_shape(world, pos, PortalAxis::Z))
    }

    fn distance_to_edge(
        world: &dyn WorldAccess,
        reg: &PortalRegistry,
        origin: BlockPos,
        axis: PortalAxis,
        step: i32,
    ) -> i32 {
        let mut dist = 0_i32;
        while dist < MAX_PORTAL_WIDTH {
            let next_pos = axis.step_right(origin, (dist + 1) * step);
            let Ok(next_state) = world.get_block(next_pos) else {
                return -1;
            };
            if reg.is_frame_block(next_state) {
                return dist;
            }
            if !reg.is_portal_interior_replaceable(next_state) {
                return -1;
            }
            let below = BlockPos {
                x: next_pos.x,
                y: next_pos.y - 1,
                z: next_pos.z,
            };
            if !world.get_block(below).is_ok_and(|s| reg.is_frame_block(s)) {
                return -1;
            }
            dist += 1;
        }
        -1
    }

    fn measure_height_and_count(
        world: &dyn WorldAccess,
        reg: &PortalRegistry,
        bottom_left: BlockPos,
        axis: PortalAxis,
        width: i32,
    ) -> Option<(i32, usize)> {
        let geom = world.geometry();
        let mut num_portal_blocks = 0_usize;
        let mut height = 0_i32;

        while height < MAX_PORTAL_HEIGHT {
            let y = bottom_left.y + height;
            if y >= geom.max_y() {
                return None;
            }

            // Check left and right side obsidian frame columns at this row.
            let left_frame = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y,
                    z: bottom_left.z,
                },
                -1,
            );
            let right_frame = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y,
                    z: bottom_left.z,
                },
                width,
            );
            if !world
                .get_block(left_frame)
                .is_ok_and(|s| reg.is_frame_block(s))
                || !world
                    .get_block(right_frame)
                    .is_ok_and(|s| reg.is_frame_block(s))
            {
                // Could be the top frame row; verify below.
                break;
            }

            let mut row_portal_count = 0_usize;
            let mut row_is_interior = true;
            for dx in 0..width {
                let cell = axis.step_right(
                    BlockPos {
                        x: bottom_left.x,
                        y,
                        z: bottom_left.z,
                    },
                    dx,
                );
                let Ok(st) = world.get_block(cell) else {
                    return None;
                };
                if !reg.is_portal_interior_replaceable(st) {
                    row_is_interior = false;
                    break;
                }
                if reg.is_nether_portal(st) {
                    row_portal_count += 1;
                }
            }
            if !row_is_interior {
                break;
            }
            num_portal_blocks += row_portal_count;
            height += 1;
        }

        if !(MIN_PORTAL_HEIGHT..=MAX_PORTAL_HEIGHT).contains(&height) {
            return None;
        }

        // Verify solid obsidian lintel across the entire top width.
        let top_y = bottom_left.y + height;
        for dx in 0..width {
            let top_cell = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y: top_y,
                    z: bottom_left.z,
                },
                dx,
            );
            if !world
                .get_block(top_cell)
                .is_ok_and(|s| reg.is_frame_block(s))
            {
                return None;
            }
        }

        Some((height, num_portal_blocks))
    }

    #[inline]
    pub const fn is_valid(&self) -> bool {
        self.width >= MIN_PORTAL_WIDTH
            && self.width <= MAX_PORTAL_WIDTH
            && self.height >= MIN_PORTAL_HEIGHT
            && self.height <= MAX_PORTAL_HEIGHT
    }

    #[inline]
    pub const fn is_complete(&self) -> bool {
        self.is_valid() && self.num_portal_blocks == (self.width as usize) * (self.height as usize)
    }

    /// Fills all interior cells with `nether_portal[axis=x|z]` blocks.
    pub fn create_portal_blocks(&self, world: &mut dyn WorldAccess) -> Result<usize, WorldError> {
        if !self.is_valid() {
            return Ok(0);
        }
        let reg = PortalRegistry::resolve()?;
        let portal_state = reg
            .nether_portal_state(self.axis)
            .ok_or(WorldError::Unavailable)?;

        let mut placed = 0_usize;
        for dy in 0..self.height {
            for dx in 0..self.width {
                let cell = self.axis.step_right(
                    BlockPos {
                        x: self.bottom_left.x,
                        y: self.bottom_left.y + dy,
                        z: self.bottom_left.z,
                    },
                    dx,
                );
                world.set_block(cell, portal_state)?;
                placed += 1;
            }
        }
        Ok(placed)
    }

    /// Returns the bottom-center interior position for spawning/teleporting entities.
    #[inline]
    pub fn center_bottom_pos(&self) -> [f64; 3] {
        let half_w = f64::from(self.width) * 0.5;
        match self.axis {
            PortalAxis::X => [
                f64::from(self.bottom_left.x) + half_w,
                f64::from(self.bottom_left.y),
                f64::from(self.bottom_left.z) + 0.5,
            ],
            PortalAxis::Z => [
                f64::from(self.bottom_left.x) + 0.5,
                f64::from(self.bottom_left.y),
                f64::from(self.bottom_left.z) + half_w,
            ],
        }
    }
}

/// Attempts to ignite a Nether portal inside `target_pos` (e.g., via `flint_and_steel`,
/// `fire_charge`, or `None` for ambient fire ignition).
pub fn try_ignite_nether_portal(
    world: &mut dyn WorldAccess,
    events: &mut dyn EntityWorldAccess,
    target_pos: BlockPos,
    used_item: Option<VanillaItemId>,
) -> Result<Option<PortalShape>, WorldError> {
    let reg = PortalRegistry::resolve()?;
    if let Some(item) = used_item {
        let is_igniter = Some(item) == reg.flint_and_steel || Some(item) == reg.fire_charge;
        if !is_igniter {
            return Ok(None);
        }
    }

    let dim = world.dimension();
    if !matches!(dim, DimensionId::Overworld | DimensionId::Nether) {
        return Ok(None);
    }

    let Some(shape) = PortalShape::find_empty_portal_shape_any_axis(world, target_pos) else {
        return Ok(None);
    };
    if !shape.is_valid() || shape.is_complete() {
        return Ok(None);
    }

    shape.create_portal_blocks(world)?;
    let sound_pos = [
        f64::from(target_pos.x) + 0.5,
        f64::from(target_pos.y) + 0.5,
        f64::from(target_pos.z) + 0.5,
    ];
    if let Some(item) = used_item {
        let sound = if Some(item) == reg.fire_charge {
            SOUND_FIRE_CHARGE_USE
        } else {
            SOUND_FLINT_AND_STEEL_USE
        };
        events.emit_sound(sound_pos, sound, 1.0, 1.0);
    }
    events.emit_sound(sound_pos, SOUND_PORTAL_TRIGGER, 0.5, 1.0);
    Ok(Some(shape))
}

/// Breaks invalid `nether_portal` blocks when frame `obsidian` or adjacent portal blocks
/// are broken, propagating across the connected portal plane (`NetherPortalBlock.updateShape`).
/// Returns the number of broken `nether_portal` blocks.
pub fn update_nether_portal_neighbors(
    world: &mut dyn WorldAccess,
    broken_or_changed_pos: BlockPos,
) -> Result<usize, WorldError> {
    let reg = PortalRegistry::resolve()?;
    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();

    queue.push_back(broken_or_changed_pos);
    for dir_pos in [
        BlockPos {
            x: broken_or_changed_pos.x - 1,
            y: broken_or_changed_pos.y,
            z: broken_or_changed_pos.z,
        },
        BlockPos {
            x: broken_or_changed_pos.x + 1,
            y: broken_or_changed_pos.y,
            z: broken_or_changed_pos.z,
        },
        BlockPos {
            x: broken_or_changed_pos.x,
            y: broken_or_changed_pos.y - 1,
            z: broken_or_changed_pos.z,
        },
        BlockPos {
            x: broken_or_changed_pos.x,
            y: broken_or_changed_pos.y + 1,
            z: broken_or_changed_pos.z,
        },
        BlockPos {
            x: broken_or_changed_pos.x,
            y: broken_or_changed_pos.y,
            z: broken_or_changed_pos.z - 1,
        },
        BlockPos {
            x: broken_or_changed_pos.x,
            y: broken_or_changed_pos.y,
            z: broken_or_changed_pos.z + 1,
        },
    ] {
        queue.push_back(dir_pos);
    }

    let mut broken = 0_usize;
    while let Some(pos) = queue.pop_front() {
        if broken >= 512 {
            break;
        }
        if !visited.insert(pos) {
            continue;
        }
        let Ok(st) = world.get_block(pos) else {
            continue;
        };
        if !reg.is_nether_portal(st) {
            continue;
        }
        let Some(axis) = get_property(st, "axis").and_then(PortalAxis::from_axis_str) else {
            continue;
        };

        let left = axis.step_right(pos, -1);
        let right = axis.step_right(pos, 1);
        let down = BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        };
        let up = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };

        let valid_neighbor = |n_pos: BlockPos| -> bool {
            let Ok(nst) = world.get_block(n_pos) else {
                return false;
            };
            reg.is_frame_block(nst)
                || (reg.is_nether_portal(nst)
                    && get_property(nst, "axis").and_then(PortalAxis::from_axis_str) == Some(axis))
        };

        if !valid_neighbor(left)
            || !valid_neighbor(right)
            || !valid_neighbor(down)
            || !valid_neighbor(up)
        {
            world.set_block(pos, VanillaBlockState::AIR)?;
            broken += 1;
            for n_pos in [left, right, down, up] {
                visited.remove(&n_pos);
                queue.push_back(n_pos);
            }
        }
    }

    Ok(broken)
}

// ---------------------------------------------------------------------------
// 2. PortalForcer & 1:8 / 8:1 Dimension Linking
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimensionTransfer {
    pub from_dimension: DimensionId,
    pub to_dimension: DimensionId,
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub data_to_keep: u8,
    pub portal_cooldown: u32,
    pub play_travel_sound: bool,
}

/// Clockwise square spiral starting at the center, then east and south.
fn spiral(radius: i32) -> impl Iterator<Item = (i32, i32)> {
    let mut x = 0_i32;
    let mut z = 0_i32;
    let mut dx = 1;
    let mut dz = 0;
    let side = (2 * radius + 1) as usize;
    (0..side * side).map(move |_| {
        let point = (x, z);
        if (x > 0 && x == 1 - z) || (x < 0 && x == -z) || (x != 0 && x == z) {
            (dx, dz) = (-dz, dx);
        }
        x += dx;
        z += dz;
        point
    })
}

pub struct PortalForcer;

impl PortalForcer {
    /// Converts coordinates between Overworld and Nether using vanilla 1:8 / 8:1 scaling,
    /// clamping to the destination dimension's world border and playable Y bounds.
    pub fn scale_coordinates(
        pos: BlockPos,
        from_dim: DimensionId,
        to_dim: DimensionId,
    ) -> BlockPos {
        let scale = from_dim.coordinate_scale() / to_dim.coordinate_scale();
        let scaled_x = (f64::from(pos.x) * scale).floor().clamp(
            f64::from(-WORLD_BORDER_CLAMP),
            f64::from(WORLD_BORDER_CLAMP),
        ) as i32;
        let scaled_z = (f64::from(pos.z) * scale).floor().clamp(
            f64::from(-WORLD_BORDER_CLAMP),
            f64::from(WORLD_BORDER_CLAMP),
        ) as i32;
        let clamped_y = match to_dim {
            DimensionId::Nether => pos.y.clamp(NETHER_PORTAL_MIN_Y, NETHER_PORTAL_MAX_Y),
            DimensionId::Overworld => pos.y.clamp(OVERWORLD_PORTAL_MIN_Y, OVERWORLD_PORTAL_MAX_Y),
            DimensionId::End => pos.y.clamp(0, 255),
        };
        BlockPos {
            x: scaled_x,
            y: clamped_y,
            z: scaled_z,
        }
    }

    #[inline]
    pub const fn search_radius(dest_dim: DimensionId) -> i32 {
        match dest_dim {
            DimensionId::Nether => NETHER_PORTAL_SEARCH_RADIUS,
            DimensionId::Overworld | DimensionId::End => OVERWORLD_PORTAL_SEARCH_RADIUS,
        }
    }

    /// Searches a spiral neighborhood around `target_pos` (radius 128 for Overworld, 16 for Nether)
    /// for the closest existing `nether_portal` block.
    pub fn find_closest_portal_position(
        world: &dyn WorldAccess,
        target_pos: BlockPos,
        dest_dim: DimensionId,
    ) -> Option<BlockPos> {
        let radius = Self::search_radius(dest_dim);
        let (min_y, max_y) = match dest_dim {
            DimensionId::Nether => (NETHER_PORTAL_MIN_Y, NETHER_PORTAL_MAX_Y),
            DimensionId::Overworld => (OVERWORLD_PORTAL_MIN_Y, OVERWORLD_PORTAL_MAX_Y),
            DimensionId::End => (0, 255),
        };
        Self::find_closest_portal_in_range(world, target_pos, radius, min_y, max_y)
    }

    /// Bounded spiral search for the closest `nether_portal` block within `radius` and `min_y..=max_y`.
    /// Spiraling outward allows early exit as soon as `ring^2 > best_dist_sq`.
    pub fn find_closest_portal_in_range(
        world: &dyn WorldAccess,
        target_pos: BlockPos,
        radius: i32,
        min_y: i32,
        max_y: i32,
    ) -> Option<BlockPos> {
        let reg = PortalRegistry::resolve().ok()?;
        let geom = world.geometry();
        let lo_y = min_y.max(geom.min_y);
        let hi_y = max_y.min(geom.max_y() - 1);
        if lo_y > hi_y || !(0..=OVERWORLD_PORTAL_SEARCH_RADIUS).contains(&radius) {
            return None;
        }
        let mut best: Option<(i64, BlockPos)> = None;
        let mut consider = |p: BlockPos| {
            if p.x.unsigned_abs() > WORLD_BORDER_CLAMP as u32
                || p.z.unsigned_abs() > WORLD_BORDER_CLAMP as u32
                || !(lo_y..=hi_y).contains(&p.y)
                || p.x.abs_diff(target_pos.x) > radius as u32
                || p.z.abs_diff(target_pos.z) > radius as u32
            {
                return;
            }
            let dx = i64::from(p.x) - i64::from(target_pos.x);
            let dy = i64::from(p.y) - i64::from(target_pos.y);
            let dz = i64::from(p.z) - i64::from(target_pos.z);
            let d2 = dx * dx + dy * dy + dz * dz;
            if best.is_none_or(|(d, prev)| (d2, p.y) < (d, prev.y))
                && world.get_block(p).is_ok_and(|s| reg.is_nether_portal(s))
            {
                best = Some((d2, p));
            }
        };
        if !world.visit_portal_pois(target_pos, radius, &mut consider) {
            for (dx, dz) in spiral(radius) {
                let Some(x) = target_pos.x.checked_add(dx) else {
                    continue;
                };
                let Some(z) = target_pos.z.checked_add(dz) else {
                    continue;
                };
                for y in lo_y..=hi_y {
                    consider(BlockPos { x, y, z });
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Prefer a supported frame with both exits clear, then a narrow frame.
    /// In the void, build a landing one block beyond each side of the opening.
    pub fn create_portal(
        world: &mut dyn WorldAccess,
        target_pos: BlockPos,
        axis: PortalAxis,
    ) -> Result<PortalShape, WorldError> {
        let reg = PortalRegistry::resolve()?;
        let dim = world.dimension();
        let geom = world.geometry();
        let build_min_y = geom.min_y + 1;
        let build_max_y = (geom.max_y() - 4).min(if dim == DimensionId::Nether {
            NETHER_PORTAL_MAX_Y - 3
        } else {
            OVERWORLD_PORTAL_MAX_Y - 3
        });
        let target_pos = BlockPos {
            x: target_pos
                .x
                .clamp(-WORLD_BORDER_CLAMP + 2, WORLD_BORDER_CLAMP - 2),
            z: target_pos
                .z
                .clamp(-WORLD_BORDER_CLAMP + 2, WORLD_BORDER_CLAMP - 2),
            ..target_pos
        };
        let mut best_full: Option<(i64, BlockPos)> = None;
        let mut best_narrow: Option<(i64, BlockPos)> = None;
        'search: for (dx, dz) in spiral(16) {
            let x = target_pos.x + dx;
            let z = target_pos.z + dz;
            if x.abs() > WORLD_BORDER_CLAMP - 2 || z.abs() > WORLD_BORDER_CLAMP - 2 {
                continue;
            }
            let horizontal = i64::from(dx * dx + dz * dz);
            if best_full.is_some_and(|(d, _)| horizontal >= d) {
                continue;
            }
            for y in (build_min_y..=build_max_y).rev() {
                let base = BlockPos { x, y, z };
                let dy = i64::from(y) - i64::from(target_pos.y);
                let d2 = horizontal + dy * dy;
                if best_full.is_some_and(|(d, _)| d2 >= d)
                    || !Self::can_host_frame(world, base, axis, 1)
                {
                    continue;
                }
                if Self::can_host_frame(world, base, axis, 3) {
                    best_full = Some((d2, base));
                    if d2 == 0 {
                        break 'search;
                    }
                } else if best_narrow.is_none_or(|(d, _)| d2 < d) {
                    best_narrow = Some((d2, base));
                }
            }
        }

        let (origin, needs_platform) = if let Some((_, pos)) = best_full {
            (pos, false)
        } else if let Some((_, pos)) = best_narrow {
            (pos, false)
        } else {
            let fallback_y = target_pos.y.clamp(70.max(build_min_y), build_max_y - 6);
            (
                BlockPos {
                    x: target_pos.x,
                    y: fallback_y,
                    z: target_pos.z,
                },
                true,
            )
        };

        if needs_platform {
            for perp in -1..=1 {
                for along in 0..=1 {
                    let column = axis.step_perp(axis.step_right(origin, along), perp);
                    for dy in -1..=2 {
                        let block = if dy < 0 {
                            reg.obsidian_state
                        } else {
                            VanillaBlockState::AIR
                        };
                        world.set_block(
                            BlockPos {
                                y: column.y + dy,
                                ..column
                            },
                            block,
                        )?;
                    }
                }
            }
        }

        // Place the 4x5 obsidian frame (bottom_left is at origin + (0, 0, 0) for interior).
        // Bottom & top bars (along in -1..=2, dy in -1 and 3):
        for along in -1..=2_i32 {
            let bot = axis.step_right(
                BlockPos {
                    x: origin.x,
                    y: origin.y - 1,
                    z: origin.z,
                },
                along,
            );
            let top = axis.step_right(
                BlockPos {
                    x: origin.x,
                    y: origin.y + 3,
                    z: origin.z,
                },
                along,
            );
            world.set_block(bot, reg.obsidian_state)?;
            world.set_block(top, reg.obsidian_state)?;
        }
        // Left & right pillars (along = -1 and 2, dy in 0..=2):
        for dy in 0..=2_i32 {
            let left = axis.step_right(
                BlockPos {
                    x: origin.x,
                    y: origin.y + dy,
                    z: origin.z,
                },
                -1,
            );
            let right = axis.step_right(
                BlockPos {
                    x: origin.x,
                    y: origin.y + dy,
                    z: origin.z,
                },
                2,
            );
            world.set_block(left, reg.obsidian_state)?;
            world.set_block(right, reg.obsidian_state)?;
        }

        let shape = PortalShape {
            axis,
            bottom_left: origin,
            width: 2,
            height: 3,
            num_portal_blocks: 6,
        };
        shape.create_portal_blocks(world)?;
        Ok(shape)
    }

    fn can_host_frame(
        world: &dyn WorldAccess,
        origin: BlockPos,
        axis: PortalAxis,
        perp_span: i32,
    ) -> bool {
        let half_p = perp_span / 2;
        for perp in -half_p..=half_p {
            for along in -1..=2_i32 {
                let floor_p = axis.step_perp(
                    axis.step_right(
                        BlockPos {
                            x: origin.x,
                            y: origin.y - 1,
                            z: origin.z,
                        },
                        along,
                    ),
                    perp,
                );
                let Ok(floor_st) = world.get_block(floor_p) else {
                    return false;
                };
                if !blocks::is_solid(floor_st) || blocks::fluid_at(floor_st).is_some() {
                    return false;
                }
                for dy in 0..=3_i32 {
                    let air_p = BlockPos {
                        x: floor_p.x,
                        y: origin.y + dy,
                        z: floor_p.z,
                    };
                    let Ok(air_st) = world.get_block(air_p) else {
                        return false;
                    };
                    if !(is_air(air_st)
                        || (blocks::is_replaceable(air_st) && blocks::fluid_at(air_st).is_none()))
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Finds an existing portal in `dest_world` near the scaled coordinates of `source_pos`,
    /// or creates a new 4x5 portal there if none exists.
    pub fn find_or_create_destination_portal(
        source_pos: BlockPos,
        from_dim: DimensionId,
        dest_world: &mut dyn WorldAccess,
        preferred_axis: PortalAxis,
    ) -> Result<(BlockPos, PortalShape), WorldError> {
        let to_dim = dest_world.dimension();
        let target = Self::scale_coordinates(source_pos, from_dim, to_dim);
        if let Some(found) = Self::find_closest_portal_position(dest_world, target, to_dim) {
            let axis = dest_world
                .get_block(found)
                .ok()
                .and_then(|st| get_property(st, "axis"))
                .and_then(PortalAxis::from_axis_str)
                .unwrap_or(preferred_axis);
            let shape = PortalShape::find_empty_portal_shape(dest_world, found, axis).unwrap_or(
                PortalShape {
                    axis,
                    bottom_left: found,
                    width: 2,
                    height: 3,
                    num_portal_blocks: 6,
                },
            );
            return Ok((found, shape));
        }

        let created = Self::create_portal(dest_world, target, preferred_axis)?;
        Ok((created.bottom_left, created))
    }
}

// ---------------------------------------------------------------------------
// 3. Player Nether Portal Cooldown & Transition Tracker
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerPortalTracker {
    pub in_portal_ticks: u32,
    pub portal_cooldown: u32,
    pub inside_nether_portal: bool,
}

impl PlayerPortalTracker {
    pub const fn new() -> Self {
        Self {
            in_portal_ticks: 0,
            portal_cooldown: 0,
            inside_nether_portal: false,
        }
    }

    #[inline]
    pub const fn required_wait_ticks(is_creative: bool) -> u32 {
        if is_creative {
            NETHER_PORTAL_CREATIVE_WAIT_TICKS
        } else {
            NETHER_PORTAL_WAIT_TICKS
        }
    }

    /// Advances one server tick for a player, returning `true` when the player is ready to
    /// transfer through the Nether portal (`80` ticks survival, `1` tick creative).
    pub fn tick(&mut self, standing_in_portal: bool, is_creative: bool) -> bool {
        self.tick_with_delay(standing_in_portal, Self::required_wait_ticks(is_creative))
    }

    /// A configured zero delay transfers on the first occupied tick.
    pub fn tick_with_delay(&mut self, standing_in_portal: bool, delay: u32) -> bool {
        if self.portal_cooldown > 0 {
            self.portal_cooldown -= 1;
            self.inside_nether_portal = standing_in_portal;
            if !standing_in_portal {
                self.in_portal_ticks = 0;
            }
            return false;
        }

        self.inside_nether_portal = standing_in_portal;
        if !standing_in_portal {
            self.in_portal_ticks = 0;
            return false;
        }

        self.in_portal_ticks = self.in_portal_ticks.saturating_add(1);
        if self.in_portal_ticks >= delay.max(1) {
            self.in_portal_ticks = 0;
            self.portal_cooldown = DEFAULT_PORTAL_COOLDOWN_TICKS;
            true
        } else {
            false
        }
    }
}

/// Transfers a player through a Nether portal (`Overworld <-> Nether`), using `PortalForcer`
/// `1:8` / `8:1` linking and returning a `DimensionTransfer` preserving state (`DATA_KEPT_ALL`).
pub fn travel_nether_portal(
    from_dim: DimensionId,
    source_pos: BlockPos,
    dest_world: &mut dyn WorldAccess,
    preferred_axis: PortalAxis,
    yaw: f32,
    pitch: f32,
) -> Result<DimensionTransfer, WorldError> {
    let to_dim = dest_world.dimension();
    let (_, shape) = PortalForcer::find_or_create_destination_portal(
        source_pos,
        from_dim,
        dest_world,
        preferred_axis,
    )?;
    Ok(DimensionTransfer {
        from_dimension: from_dim,
        to_dimension: to_dim,
        position: shape.center_bottom_pos(),
        yaw,
        pitch,
        data_to_keep: DATA_KEPT_ALL,
        portal_cooldown: DEFAULT_PORTAL_COOLDOWN_TICKS,
        play_travel_sound: true,
    })
}

// ---------------------------------------------------------------------------
// 4. Stronghold 12-Frame End Portal & End Spawn Platform
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndPortalInsertOutcome {
    NotAnEmptyFrame,
    EyeInserted {
        frame_pos: BlockPos,
        portal_activated: bool,
        interior_center: Option<BlockPos>,
    },
}

/// Cardinal inward directions for the 4 sides of a Stronghold `5x5`-minus-corners End portal ring.
fn expected_inward_facing(dx: i32, dz: i32) -> Option<&'static str> {
    match (dx, dz) {
        (-1..=1, -2) => Some("south"), // North wall faces South (inward)
        (-1..=1, 2) => Some("north"),  // South wall faces North (inward)
        (-2, -1..=1) => Some("east"),  // West wall faces East (inward)
        (2, -1..=1) => Some("west"),   // East wall faces West (inward)
        _ => None,
    }
}

/// Checks whether `(cx, y, cz)` is the center of a complete 12-frame `end_portal_frame[eye=true]`
/// ring where all 12 frames face inward.
pub fn is_complete_end_portal_ring(world: &dyn WorldAccess, center: BlockPos) -> bool {
    let Ok(reg) = PortalRegistry::resolve() else {
        return false;
    };
    for dz in -2..=2_i32 {
        for dx in -2..=2_i32 {
            let Some(want_facing) = expected_inward_facing(dx, dz) else {
                continue;
            };
            let pos = BlockPos {
                x: center.x + dx,
                y: center.y,
                z: center.z + dz,
            };
            let Ok(st) = world.get_block(pos) else {
                return false;
            };
            if state_to_block(st) != Some(reg.end_portal_frame) {
                return false;
            }
            if get_property(st, "eye") != Some("true") {
                return false;
            }
            if get_property(st, "facing") != Some(want_facing) {
                return false;
            }
        }
    }
    true
}

/// Inserts an Eye of Ender into `end_portal_frame` at `frame_pos`, emits `1503` / `610`,
/// and if this completes the 12-frame inward-facing ring, fills the `3x3` interior with
/// `end_portal` blocks and emits `1038` / `611`.
pub fn insert_eye_of_ender(
    world: &mut dyn WorldAccess,
    events: &mut dyn EntityWorldAccess,
    frame_pos: BlockPos,
) -> Result<EndPortalInsertOutcome, WorldError> {
    let reg = PortalRegistry::resolve()?;
    let current = world.get_block(frame_pos)?;
    if state_to_block(current) != Some(reg.end_portal_frame) {
        return Ok(EndPortalInsertOutcome::NotAnEmptyFrame);
    }
    if get_property(current, "eye") == Some("true") {
        return Ok(EndPortalInsertOutcome::NotAnEmptyFrame);
    }

    let filled = with_property(current, "eye", "true").ok_or(WorldError::Unavailable)?;
    world.set_block(frame_pos, filled)?;

    let sound_pos = [
        f64::from(frame_pos.x) + 0.5,
        f64::from(frame_pos.y) + 0.5,
        f64::from(frame_pos.z) + 0.5,
    ];
    events.emit_level_event(frame_pos, LEVEL_EVENT_END_PORTAL_FRAME_FILL, 0);
    events.emit_sound(sound_pos, SOUND_END_PORTAL_FRAME_FILL, 1.0, 1.0);

    // Search candidate ring centers within [-2..=2] x [-2..=2] around `frame_pos`.
    let mut activated_center: Option<BlockPos> = None;
    'outer: for cz in (frame_pos.z - 2)..=(frame_pos.z + 2) {
        for cx in (frame_pos.x - 2)..=(frame_pos.x + 2) {
            let candidate = BlockPos {
                x: cx,
                y: frame_pos.y,
                z: cz,
            };
            if is_complete_end_portal_ring(world, candidate) {
                for iz in -1..=1_i32 {
                    for ix in -1..=1_i32 {
                        let interior = BlockPos {
                            x: candidate.x + ix,
                            y: candidate.y,
                            z: candidate.z + iz,
                        };
                        world.set_block(interior, reg.end_portal_state)?;
                    }
                }
                events.emit_level_event(candidate, LEVEL_EVENT_SOUND_END_PORTAL_SPAWN, 0);
                events.emit_sound(
                    [
                        f64::from(candidate.x) + 0.5,
                        f64::from(candidate.y) + 0.5,
                        f64::from(candidate.z) + 0.5,
                    ],
                    SOUND_END_PORTAL_SPAWN,
                    1.0,
                    1.0,
                );
                activated_center = Some(candidate);
                break 'outer;
            }
        }
    }

    Ok(EndPortalInsertOutcome::EyeInserted {
        frame_pos,
        portal_activated: activated_center.is_some(),
        interior_center: activated_center,
    })
}

/// Generates the vanilla `5x5` obsidian arrival platform at `(98..=102, 48, -2..=2)`
/// and clears 3 layers of `air` (`y = 49..=51`) above it (`EndPlatformFeature.java`).
pub fn generate_end_spawn_platform(world: &mut dyn WorldAccess) -> Result<(), WorldError> {
    let reg = PortalRegistry::resolve()?;
    for x in END_PLATFORM_MIN_X..=END_PLATFORM_MAX_X {
        for z in END_PLATFORM_MIN_Z..=END_PLATFORM_MAX_Z {
            world.set_block(
                BlockPos {
                    x,
                    y: END_PLATFORM_Y,
                    z,
                },
                reg.obsidian_state,
            )?;
            for y in (END_PLATFORM_Y + 1)..=END_PLATFORM_AIR_TOP_Y {
                world.set_block(BlockPos { x, y, z }, VanillaBlockState::AIR)?;
            }
        }
    }
    Ok(())
}

/// Handles entering an `end_portal` block:
/// - `Overworld -> End`: generates the `5x5` obsidian platform at `y = 48` and transfers to `(100.5, 49.0, 0.5)`.
/// - `End -> Overworld`: returns to `player_respawn` if set, otherwise `world_spawn`, preserving
///   inventory/XP/health via `DATA_KEPT_ALL = 0x03`.
pub fn enter_end_portal(
    from_dim: DimensionId,
    dest_world: &mut dyn WorldAccess,
    player_respawn: Option<(DimensionId, BlockPos)>,
    world_spawn: BlockPos,
) -> Result<DimensionTransfer, WorldError> {
    match from_dim {
        DimensionId::Overworld | DimensionId::Nether => {
            generate_end_spawn_platform(dest_world)?;
            Ok(DimensionTransfer {
                from_dimension: from_dim,
                to_dimension: DimensionId::End,
                position: [
                    f64::from(END_SPAWN_POS.x) + 0.5,
                    f64::from(END_SPAWN_POS.y),
                    f64::from(END_SPAWN_POS.z) + 0.5,
                ],
                yaw: 90.0,
                pitch: 0.0,
                data_to_keep: DATA_KEPT_ALL,
                portal_cooldown: 0,
                play_travel_sound: true,
            })
        }
        DimensionId::End => {
            let (dest_dim, dest_pos) =
                player_respawn.unwrap_or((DimensionId::Overworld, world_spawn));
            Ok(DimensionTransfer {
                from_dimension: DimensionId::End,
                to_dimension: dest_dim,
                position: [
                    f64::from(dest_pos.x) + 0.5,
                    f64::from(dest_pos.y),
                    f64::from(dest_pos.z) + 0.5,
                ],
                yaw: 0.0,
                pitch: 0.0,
                data_to_keep: DATA_KEPT_ALL,
                portal_cooldown: 0,
                play_travel_sound: false,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// 5. End Gateway Teleportation (`EndGatewayBlock` / `TheEndGatewayBlockEntity`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndGatewayState {
    pub pos: BlockPos,
    pub exit_portal: Option<BlockPos>,
    pub exact_teleport: bool,
    pub age: u64,
    pub teleport_cooldown: u32,
}

impl EndGatewayState {
    pub const fn new(pos: BlockPos) -> Self {
        Self {
            pos,
            exit_portal: None,
            exact_teleport: false,
            age: 0,
            teleport_cooldown: 0,
        }
    }

    pub const fn with_exit(pos: BlockPos, exit_portal: BlockPos, exact_teleport: bool) -> Self {
        Self {
            pos,
            exit_portal: Some(exit_portal),
            exact_teleport,
            age: 0,
            teleport_cooldown: 0,
        }
    }

    #[inline]
    pub const fn is_cooling_down(&self) -> bool {
        self.teleport_cooldown > 0
    }

    pub fn tick(&mut self) {
        self.age = self.age.saturating_add(1);
        self.teleport_cooldown = self.teleport_cooldown.saturating_sub(1);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GatewayTeleportResult {
    pub teleported: bool,
    pub destination: [f64; 3],
    pub resolved_exit_portal: BlockPos,
    pub cooldown_set: u32,
}

/// Computes an outer-island exit anchor (`r >= 1000`) from a gateway block's direction.
pub fn compute_outer_gateway_exit_anchor(gateway_pos: BlockPos) -> BlockPos {
    let fx = f64::from(gateway_pos.x);
    let fz = f64::from(gateway_pos.z);
    let len = (fx * fx + fz * fz).sqrt();
    let (nx, nz) = if len > 1.0e-5 {
        (fx / len, fz / len)
    } else {
        (1.0, 0.0)
    };
    let ex = (nx * END_OUTER_ISLAND_DEFAULT_RADIUS).round() as i32;
    let ez = (nz * END_OUTER_ISLAND_DEFAULT_RADIUS).round() as i32;
    BlockPos {
        x: ex,
        y: 75,
        z: ez,
    }
}

/// Searches a `11x11` neighborhood around `anchor` (from `y = 127` down to `y = 1`) for the highest
/// solid block with 2 blocks of air clearance above it.
pub fn find_safe_gateway_landing(world: &dyn WorldAccess, anchor: BlockPos) -> Option<BlockPos> {
    let geom = world.geometry();
    let hi_y = 127.min(geom.max_y() - 3);
    let lo_y = 1.max(geom.min_y);

    let mut best: Option<(i64, BlockPos)> = None;
    for dx in -5..=5_i32 {
        for dz in -5..=5_i32 {
            let x = anchor.x + dx;
            let z = anchor.z + dz;
            if x * x + z * z < 16 {
                continue;
            }
            for y in (lo_y..=hi_y).rev() {
                let floor_p = BlockPos { x, y, z };
                let Ok(floor_st) = world.get_block(floor_p) else {
                    continue;
                };
                if !blocks::is_solid(floor_st) || blocks::fluid_at(floor_st).is_some() {
                    continue;
                }
                let above1 = world
                    .get_block(BlockPos { x, y: y + 1, z })
                    .unwrap_or(VanillaBlockState::AIR);
                let above2 = world
                    .get_block(BlockPos { x, y: y + 2, z })
                    .unwrap_or(VanillaBlockState::AIR);
                if is_air(above1) && is_air(above2) {
                    let d2 = i64::from(dx * dx + dz * dz);
                    let landing = BlockPos { x, y: y + 1, z };
                    if best.is_none_or(|(bd, _)| d2 < bd) {
                        best = Some((d2, landing));
                    }
                    break;
                }
            }
        }
    }

    best.map(|(_, pos)| pos)
}

/// Teleports an entity through an End gateway, enforcing `teleport_cooldown`, resolving an outer
/// island exit (`r >= 1000`) if unlinked, and falling back to a `3x3` `end_stone` landing pad
/// if over the End void.
pub fn enter_end_gateway(
    end_world: &mut dyn WorldAccess,
    gateway: &mut EndGatewayState,
) -> Result<GatewayTeleportResult, WorldError> {
    let reg = PortalRegistry::resolve()?;
    if gateway.is_cooling_down() {
        return Ok(GatewayTeleportResult {
            teleported: false,
            destination: [
                f64::from(gateway.pos.x) + 0.5,
                f64::from(gateway.pos.y) + 0.5,
                f64::from(gateway.pos.z) + 0.5,
            ],
            resolved_exit_portal: gateway.exit_portal.unwrap_or(gateway.pos),
            cooldown_set: gateway.teleport_cooldown,
        });
    }

    let exit_anchor = match gateway.exit_portal {
        Some(existing) => existing,
        None => {
            let computed = compute_outer_gateway_exit_anchor(gateway.pos);
            gateway.exit_portal = Some(computed);
            computed
        }
    };

    let landing = if gateway.exact_teleport {
        exit_anchor
    } else if let Some(safe) = find_safe_gateway_landing(end_world, exit_anchor) {
        safe
    } else {
        // Construct a safe 3x3 End stone landing pad at the anchor if over void.
        let pad_y = exit_anchor.y.clamp(10, 120);
        for dx in -1..=1_i32 {
            for dz in -1..=1_i32 {
                end_world.set_block(
                    BlockPos {
                        x: exit_anchor.x + dx,
                        y: pad_y - 1,
                        z: exit_anchor.z + dz,
                    },
                    reg.end_stone_state,
                )?;
                end_world.set_block(
                    BlockPos {
                        x: exit_anchor.x + dx,
                        y: pad_y,
                        z: exit_anchor.z + dz,
                    },
                    VanillaBlockState::AIR,
                )?;
                end_world.set_block(
                    BlockPos {
                        x: exit_anchor.x + dx,
                        y: pad_y + 1,
                        z: exit_anchor.z + dz,
                    },
                    VanillaBlockState::AIR,
                )?;
            }
        }
        BlockPos {
            x: exit_anchor.x,
            y: pad_y,
            z: exit_anchor.z,
        }
    };

    gateway.teleport_cooldown = END_GATEWAY_COOLDOWN_TICKS;
    Ok(GatewayTeleportResult {
        teleported: true,
        destination: [
            f64::from(landing.x) + 0.5,
            f64::from(landing.y),
            f64::from(landing.z) + 0.5,
        ],
        resolved_exit_portal: exit_anchor,
        cooldown_set: END_GATEWAY_COOLDOWN_TICKS,
    })
}

/// Checks if `geometry` has standard End dimensions (`0..256`).
#[inline]
pub const fn is_valid_end_gateway_pos(geometry: DimensionGeometry, pos: BlockPos) -> bool {
    geometry.contains_y(pos.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockEntityRecord;
    use std::collections::HashMap;

    struct TestWorld {
        dim: DimensionId,
        blocks: HashMap<BlockPos, VanillaBlockState>,
    }

    impl TestWorld {
        fn new(dim: DimensionId) -> Self {
            Self {
                dim,
                blocks: HashMap::new(),
            }
        }
    }

    impl WorldAccess for TestWorld {
        fn dimension(&self) -> DimensionId {
            self.dim
        }

        fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
            Ok(self
                .blocks
                .get(&pos)
                .copied()
                .unwrap_or(VanillaBlockState::AIR))
        }

        fn set_block(
            &mut self,
            pos: BlockPos,
            state: VanillaBlockState,
        ) -> Result<VanillaBlockState, WorldError> {
            let prev = self.get_block(pos)?;
            if state == VanillaBlockState::AIR {
                self.blocks.remove(&pos);
            } else {
                self.blocks.insert(pos, state);
            }
            Ok(prev)
        }

        fn get_block_entity(&self, _pos: BlockPos) -> Option<&BlockEntityRecord> {
            None
        }

        fn set_block_entity(&mut self, _record: BlockEntityRecord) -> Result<(), WorldError> {
            Ok(())
        }

        fn remove_block_entity(&mut self, _pos: BlockPos) -> Option<BlockEntityRecord> {
            None
        }
    }

    #[derive(Default)]
    struct TestEvents {
        sounds: Vec<([f64; 3], u16)>,
        level_events: Vec<(BlockPos, u32, i32)>,
    }

    impl EntityWorldAccess for TestEvents {
        fn spawn_item(
            &mut self,
            _pos: [f64; 3],
            _item: VanillaItemId,
            _count: u8,
        ) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn spawn_xp_orb(&mut self, _pos: [f64; 3], _amount: u32) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn spawn_falling_block(
            &mut self,
            _pos: BlockPos,
            _state: VanillaBlockState,
        ) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn trigger_explosion(
            &mut self,
            _pos: [f64; 3],
            _power: f32,
            _fire: bool,
            _break_blocks: bool,
        ) -> Result<(), WorldError> {
            Ok(())
        }

        fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}

        fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, _volume: f32, _pitch: f32) {
            self.sounds.push((pos, sound_id));
        }

        fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32) {
            self.level_events.push((pos, event_id, data));
        }
    }

    fn build_obsidian_frame(
        world: &mut TestWorld,
        bottom_left: BlockPos,
        width: i32,
        height: i32,
        axis: PortalAxis,
    ) -> Result<(), String> {
        let obs = blocks::default_state_by_name("obsidian").ok_or("missing obsidian")?;
        for along in 0..width {
            let bot = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y: bottom_left.y - 1,
                    z: bottom_left.z,
                },
                along,
            );
            let top = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y: bottom_left.y + height,
                    z: bottom_left.z,
                },
                along,
            );
            world.set_block(bot, obs).map_err(|e| format!("{e:?}"))?;
            world.set_block(top, obs).map_err(|e| format!("{e:?}"))?;
        }
        for dy in 0..height {
            let left = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y: bottom_left.y + dy,
                    z: bottom_left.z,
                },
                -1,
            );
            let right = axis.step_right(
                BlockPos {
                    x: bottom_left.x,
                    y: bottom_left.y + dy,
                    z: bottom_left.z,
                },
                width,
            );
            world.set_block(left, obs).map_err(|e| format!("{e:?}"))?;
            world.set_block(right, obs).map_err(|e| format!("{e:?}"))?;
        }
        Ok(())
    }

    #[test]
    fn nether_portal_shape_ignition_and_frame_break() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut events = TestEvents::default();

        // 4x5 frame (2x3 interior) without corners along Z axis.
        let bl = BlockPos {
            x: 10,
            y: 65,
            z: 20,
        };
        build_obsidian_frame(&mut world, bl, 2, 3, PortalAxis::Z)?;

        let flint = item_from_name("flint_and_steel").ok_or("missing flint_and_steel")?;
        let lit = try_ignite_nether_portal(
            &mut world,
            &mut events,
            BlockPos {
                x: 10,
                y: 65,
                z: 21,
            },
            Some(flint),
        )
        .map_err(|e| format!("{e:?}"))?
        .ok_or("expected portal ignition")?;

        assert_eq!(lit.axis, PortalAxis::Z);
        assert_eq!(lit.width, 2);
        assert_eq!(lit.height, 3);
        let p_state = world.get_block(bl).map_err(|e| format!("{e:?}"))?;
        assert_eq!(get_property(p_state, "axis"), Some("z"));

        // Breaking one frame obsidian breaks all 6 portal blocks.
        let broken_obs = BlockPos {
            x: 10,
            y: 64,
            z: 20,
        };
        world
            .set_block(broken_obs, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        let removed =
            update_nether_portal_neighbors(&mut world, broken_obs).map_err(|e| format!("{e:?}"))?;
        assert_eq!(removed, 6);
        assert_eq!(
            world.get_block(bl).map_err(|e| format!("{e:?}"))?,
            VanillaBlockState::AIR
        );

        // Max 23x23 frame (21x21 interior) along X axis.
        let big_bl = BlockPos {
            x: 100,
            y: 65,
            z: 0,
        };
        build_obsidian_frame(&mut world, big_bl, 21, 21, PortalAxis::X)?;
        let big = PortalShape::find_empty_portal_shape(&world, big_bl, PortalAxis::X)
            .ok_or("expected 21x21 interior")?;
        assert_eq!(big.width, 21);
        assert_eq!(big.height, 21);
        Ok(())
    }

    #[test]
    fn portal_forcer_scaling_linking_and_cooldown() -> Result<(), String> {
        let ow_pos = BlockPos {
            x: 800,
            y: 70,
            z: -160,
        };
        let nether_scaled =
            PortalForcer::scale_coordinates(ow_pos, DimensionId::Overworld, DimensionId::Nether);
        assert_eq!(
            nether_scaled,
            BlockPos {
                x: 100,
                y: 70,
                z: -20
            }
        );
        let back_ow = PortalForcer::scale_coordinates(
            BlockPos {
                x: 100,
                y: 120,
                z: -20,
            },
            DimensionId::Nether,
            DimensionId::Overworld,
        );
        assert_eq!(
            back_ow,
            BlockPos {
                x: 800,
                y: 120,
                z: -160
            }
        );

        // A forced landing must preserve blocks beside the frame.
        let mut nether = TestWorld::new(DimensionId::Nether);
        let marker = BlockPos {
            x: 99,
            y: 70,
            z: -19,
        };
        let stone = blocks::default_state_by_name("stone").ok_or("stone")?;
        nether
            .set_block(marker, stone)
            .map_err(|e| format!("{e:?}"))?;
        let xfer = travel_nether_portal(
            DimensionId::Overworld,
            ow_pos,
            &mut nether,
            PortalAxis::X,
            45.0,
            0.0,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(nether.get_block(marker).ok(), Some(stone));
        assert_eq!(xfer.to_dimension, DimensionId::Nether);
        assert_eq!(xfer.data_to_keep, DATA_KEPT_ALL);
        let found =
            PortalForcer::find_closest_portal_position(&nether, nether_scaled, DimensionId::Nether)
                .ok_or("expected created nether portal")?;
        assert!((found.x - 100).abs() <= 16);

        // Cooldown: 80 ticks survival, 1 tick creative.
        let mut surv = PlayerPortalTracker::new();
        for _ in 0..79 {
            assert!(!surv.tick(true, false));
        }
        assert!(surv.tick(true, false));
        assert!(!surv.tick(true, false)); // now on 300-tick cooldown

        let mut creative = PlayerPortalTracker::new();
        assert!(creative.tick(true, true));
        Ok(())
    }

    #[test]
    fn stronghold_end_portal_and_gateway_teleport() -> Result<(), String> {
        let mut ow = TestWorld::new(DimensionId::Overworld);
        let mut events = TestEvents::default();
        let frame_base =
            blocks::default_state_by_name("end_portal_frame").ok_or("end_portal_frame")?;

        let center = BlockPos { x: 0, y: 40, z: 0 };
        let mut last_pos = center;
        for dz in -2..=2_i32 {
            for dx in -2..=2_i32 {
                let Some(facing) = expected_inward_facing(dx, dz) else {
                    continue;
                };
                let p = BlockPos {
                    x: center.x + dx,
                    y: center.y,
                    z: center.z + dz,
                };
                let with_facing =
                    with_property(frame_base, "facing", facing).ok_or("frame facing")?;
                // Pre-fill 11 eyes, leave last one empty.
                let st = if dx == 2 && dz == 1 {
                    last_pos = p;
                    with_facing
                } else {
                    with_property(with_facing, "eye", "true").ok_or("frame eye")?
                };
                ow.set_block(p, st).map_err(|e| format!("{e:?}"))?;
            }
        }

        let res =
            insert_eye_of_ender(&mut ow, &mut events, last_pos).map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            res,
            EndPortalInsertOutcome::EyeInserted {
                portal_activated: true,
                interior_center: Some(c),
                ..
            } if c == center
        ));
        let end_portal_bid = block_from_name("end_portal").ok_or("end_portal")?;
        for dz in -1..=1_i32 {
            for dx in -1..=1_i32 {
                let st = ow
                    .get_block(BlockPos {
                        x: center.x + dx,
                        y: center.y,
                        z: center.z + dz,
                    })
                    .map_err(|e| format!("{e:?}"))?;
                assert_eq!(state_to_block(st), Some(end_portal_bid));
            }
        }

        // Entering End portal generates 5x5 obsidian platform at y=48 & returns (100.5, 49.0, 0.5).
        let mut end_world = TestWorld::new(DimensionId::End);
        let to_end = enter_end_portal(
            DimensionId::Overworld,
            &mut end_world,
            None,
            BlockPos { x: 8, y: 64, z: -4 },
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(to_end.to_dimension, DimensionId::End);
        assert_eq!(to_end.position, [100.5, 49.0, 0.5]);
        let obs_bid = block_from_name("obsidian").ok_or("obsidian")?;
        assert_eq!(
            state_to_block(
                end_world
                    .get_block(BlockPos {
                        x: 98,
                        y: 48,
                        z: -2
                    })
                    .map_err(|e| format!("{e:?}"))?
            ),
            Some(obs_bid)
        );
        assert_eq!(
            end_world
                .get_block(BlockPos {
                    x: 102,
                    y: 51,
                    z: 2
                })
                .map_err(|e| format!("{e:?}"))?,
            VanillaBlockState::AIR
        );

        // Return End -> Overworld uses respawn point and DATA_KEPT_ALL = 0x03.
        let to_ow = enter_end_portal(
            DimensionId::End,
            &mut ow,
            Some((
                DimensionId::Overworld,
                BlockPos {
                    x: 120,
                    y: 72,
                    z: -30,
                },
            )),
            BlockPos { x: 0, y: 64, z: 0 },
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(to_ow.to_dimension, DimensionId::Overworld);
        assert_eq!(to_ow.position, [120.5, 72.0, -29.5]);
        assert_eq!(to_ow.data_to_keep, DATA_KEPT_ALL);

        // End Gateway teleport to r >= 1000 & cooldown check.
        let mut gw = EndGatewayState::new(BlockPos { x: 96, y: 75, z: 0 });
        let tp = enter_end_gateway(&mut end_world, &mut gw).map_err(|e| format!("{e:?}"))?;
        assert!(tp.teleported);
        let r_sq = tp.destination[0] * tp.destination[0] + tp.destination[2] * tp.destination[2];
        assert!(r_sq >= f64::from(END_OUTER_ISLAND_MIN_RADIUS * END_OUTER_ISLAND_MIN_RADIUS));
        let blocked = enter_end_gateway(&mut end_world, &mut gw).map_err(|e| format!("{e:?}"))?;
        assert!(!blocked.teleported);
        Ok(())
    }
    #[test]
    fn portal_prefers_clear_exit_over_nearer_narrow_site() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Nether);
        let target = BlockPos { x: 0, y: 75, z: 0 };
        let stone = blocks::default_state_by_name("stone").ok_or("stone")?;
        for x in -1..=2 {
            for z in [0, 4, 5, 6] {
                world
                    .set_block(BlockPos { x, y: 74, z }, stone)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        let shape = PortalForcer::create_portal(&mut world, target, PortalAxis::X)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(shape.bottom_left, BlockPos { z: 5, ..target });
        Ok(())
    }

    #[test]
    fn spiral_is_unique_and_portals_use_three_dimensional_distance() -> Result<(), String> {
        let points: Vec<_> = spiral(16).collect();
        assert_eq!(points.len(), 1089);
        assert_eq!(points.iter().collect::<HashSet<_>>().len(), 1089);
        assert!(points.iter().all(|(x, z)| x.abs() <= 16 && z.abs() <= 16));
        let mut world = TestWorld::new(DimensionId::Overworld);
        let origin = BlockPos { x: 0, y: 65, z: 0 };
        let portal = blocks::default_state_by_name("nether_portal").ok_or("portal")?;
        for y in [64, 66, 120] {
            world
                .set_block(BlockPos { y, ..origin }, portal)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(
            PortalForcer::find_closest_portal_in_range(&world, origin, 2, 0, 130),
            Some(BlockPos { y: 64, ..origin })
        );
        Ok(())
    }
}
