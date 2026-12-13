//! Clean-room MC 26.3 End island `EndDragonFight`: 10 `EndSpike` obsidian pillars,
//! 10 `EndCrystal`s, multi-part 200 HP `EnderDragon` across all 11 `DragonPhase`s,
//! exit portal podium, `dragon_egg`, 20 `end_gateway`s, 4-crystal respawn ritual,
//! and `0x09` `BossEvent` boss bar state.

mod flight;
pub use flight::{DragonFlightHistory, DragonGraph};

use std::f64::consts::PI;

use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockId, BlockPos, DimensionId, EntityWorldAccess,
    VanillaBlockState, WorldAccess, WorldError,
    blocks::{
        self, block_entity_type_from_name, block_from_name, default_state, state_to_block,
        with_property,
    },
};

use crate::{
    combat_effects::EffectId,
    entities::{
        EntityAabb, EntityDataValue, EntityInstance, EntityKindState, EntityShardManager,
        EntityTypeId, ProjectileKind, data_idx,
    },
};

/// Vanilla `EnderDragon` and `EndDragonFight` constants (`70d65961` / `2b0e90a6`).
pub const DRAGON_MAX_HEALTH: f32 = 200.0;
pub const DRAGON_FIRST_KILL_XP: u32 = 12_000;
pub const DRAGON_SUBSEQUENT_KILL_XP: u32 = 500;
pub const DRAGON_DEATH_TICKS: u32 = 200;

pub const SPIKE_COUNT: usize = 10;
pub const SPIKE_RING_RADIUS: f64 = 42.0;
pub const SPIKE_MIN_HEIGHT: i32 = 76;
pub const SPIKE_MAX_HEIGHT: i32 = 103;
pub const SPIKE_MIN_RADIUS: i32 = 2;
pub const SPIKE_MAX_RADIUS: i32 = 5;
pub const SPIKE_GUARDED_COUNT: usize = 2;

pub const CRYSTAL_HEAL_RADIUS: f64 = 32.0;
pub const CRYSTAL_HEAL_INTERVAL_TICKS: u32 = 10;
pub const CRYSTAL_HEAL_AMOUNT: f32 = 1.0;
pub const CRYSTAL_EXPLOSION_POWER: f32 = 6.0;
pub const CRYSTAL_BEAM_BREAK_DAMAGE: f32 = 10.0;

pub const MAX_END_GATEWAYS: usize = 20;
pub const END_GATEWAY_RADIUS: f64 = 96.0;
pub const END_GATEWAY_Y: i32 = 75;
pub const DEFAULT_END_PODIUM_Y: i32 = 64;

pub const SITTING_DAMAGE_TAKEOFF_THRESHOLD: f32 = 50.0; // 0.25 * 200 HP
pub const SITTING_FLAME_TICKS: u32 = 200;
pub const SITTING_SCAN_TICKS: u32 = 100;
pub const SITTING_ATTACK_TICKS: u32 = 40;
pub const SITTING_MAX_FLAME_CYCLES: u8 = 4;
pub const DRAGON_STRAFE_RANGE: f64 = 64.0;
pub const DRAGON_FIREBALL_COOLDOWN_TICKS: u32 = 60;

pub const RESPAWN_STAGE_TICKS: u32 = 100;

/// Vanilla MC 26.3 sound & level event IDs (`assets/sounds.json`, `assets/world_event.json`).
pub const SOUND_ENDER_DRAGON_AMBIENT: u16 = 589;
pub const SOUND_ENDER_DRAGON_DEATH: u16 = 590;
pub const SOUND_ENDER_DRAGON_FLAP: u16 = 592;
pub const SOUND_ENDER_DRAGON_GROWL: u16 = 593;
pub const SOUND_ENDER_DRAGON_HURT: u16 = 594;
pub const SOUND_ENDER_DRAGON_SHOOT: u16 = 595;
pub const LEVEL_EVENT_SOUND_DRAGON_DEATH: u32 = 1028;
pub const LEVEL_EVENT_ANIMATION_END_GATEWAY_SPAWN: u32 = 3000;
pub const LEVEL_EVENT_ANIMATION_DRAGON_SUMMON_ROAR: u32 = 3001;
pub const LEVEL_EVENT_PARTICLE_DRAGON_BLOCK_BREAK: u32 = 2008;

#[derive(Debug, Clone, Copy)]
struct DragonBlockPalette {
    obsidian: VanillaBlockState,
    bedrock: VanillaBlockState,
    end_portal: VanillaBlockState,
    end_gateway: VanillaBlockState,
    dragon_egg: VanillaBlockState,
    iron_bars_id: BlockId,
    wall_torch_id: BlockId,
    end_gateway_be_type: BlockEntityTypeId,
}

impl DragonBlockPalette {
    fn resolve() -> Result<Self, WorldError> {
        let obs = block_from_name("obsidian").ok_or(WorldError::Unavailable)?;
        let brk = block_from_name("bedrock").ok_or(WorldError::Unavailable)?;
        let ep = block_from_name("end_portal").ok_or(WorldError::Unavailable)?;
        let eg = block_from_name("end_gateway").ok_or(WorldError::Unavailable)?;
        let egg = block_from_name("dragon_egg").ok_or(WorldError::Unavailable)?;
        let iron_bars_id = block_from_name("iron_bars").ok_or(WorldError::Unavailable)?;
        let wall_torch_id = block_from_name("wall_torch").ok_or(WorldError::Unavailable)?;
        let end_gateway_be_type =
            block_entity_type_from_name("end_gateway").ok_or(WorldError::Unavailable)?;

        Ok(Self {
            obsidian: default_state(obs).ok_or(WorldError::Unavailable)?,
            bedrock: default_state(brk).ok_or(WorldError::Unavailable)?,
            end_portal: default_state(ep).ok_or(WorldError::Unavailable)?,
            end_gateway: default_state(eg).ok_or(WorldError::Unavailable)?,
            dragon_egg: default_state(egg).ok_or(WorldError::Unavailable)?,
            iron_bars_id,
            wall_torch_id,
            end_gateway_be_type,
        })
    }

    fn iron_bars_state(
        &self,
        north: bool,
        south: bool,
        east: bool,
        west: bool,
    ) -> Option<VanillaBlockState> {
        let mut st = default_state(self.iron_bars_id)?;
        st = with_property(st, "north", if north { "true" } else { "false" })?;
        st = with_property(st, "south", if south { "true" } else { "false" })?;
        st = with_property(st, "east", if east { "true" } else { "false" })?;
        with_property(st, "west", if west { "true" } else { "false" })
    }

    fn wall_torch_facing(&self, facing: &str) -> Option<VanillaBlockState> {
        let st = default_state(self.wall_torch_id)?;
        with_property(st, "facing", facing)
    }
}

#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

// ---------------------------------------------------------------------------
// 1. 10 Obsidian Spike Pillars (`EndSpike`s)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndSpike {
    pub index: usize,
    pub center_x: i32,
    pub center_z: i32,
    pub radius: i32,
    pub height: i32,
    pub guarded: bool,
}

impl EndSpike {
    #[inline]
    pub const fn crystal_block_pos(self) -> BlockPos {
        BlockPos {
            x: self.center_x,
            y: self.height + 1,
            z: self.center_z,
        }
    }

    #[inline]
    pub fn crystal_entity_pos(self) -> [f64; 3] {
        [
            f64::from(self.center_x) + 0.5,
            f64::from(self.height) + 1.0,
            f64::from(self.center_z) + 0.5,
        ]
    }
}

/// Computes the deterministic 10 vanilla `EndSpike` obsidian pillars for `world_seed`
/// (`radius = 42` ring around `(0, 0)` with `floor()`, heights `76..=103`, radii `2..=5`, `2` guarded).
pub fn generate_spikes_for_seed(world_seed: i64) -> [EndSpike; SPIKE_COUNT] {
    let mut sizes: [i32; SPIKE_COUNT] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    let mut rng = (world_seed as u64) ^ 0x5DEECE66D;
    for i in (1..SPIKE_COUNT).rev() {
        rng = splitmix64(rng);
        let j = (rng as usize) % (i + 1);
        sizes.swap(i, j);
    }

    let mut spikes = [EndSpike {
        index: 0,
        center_x: 0,
        center_z: 0,
        radius: 2,
        height: 76,
        guarded: false,
    }; SPIKE_COUNT];

    for i in 0..SPIKE_COUNT {
        let angle = 2.0 * (-PI + (PI / 10.0) * (i as f64));
        let center_x = (SPIKE_RING_RADIUS * angle.cos()).floor() as i32;
        let center_z = (SPIKE_RING_RADIUS * angle.sin()).floor() as i32;
        let size = sizes[i];
        let radius = 2 + size / 3; // 2..=5
        let height = 76 + size * 3; // 76..=103
        let guarded = size == 1 || size == 2; // exactly 2 guarded
        spikes[i] = EndSpike {
            index: i,
            center_x,
            center_z,
            radius,
            height,
            guarded,
        };
    }
    spikes
}

/// Places a single `EndSpike` pillar (`obsidian` column, `bedrock` cap, optional `iron_bars` cage,
/// and `EndCrystal` entity on top) into `world` and `entities`. Returns the spawned crystal ID.
pub fn place_end_spike(
    world: &mut dyn WorldAccess,
    entities: &mut EntityShardManager,
    spike: EndSpike,
    beam_target: Option<BlockPos>,
) -> Result<i32, WorldError> {
    let pal = DragonBlockPalette::resolve()?;
    let r = spike.radius;
    let r2_plus_1 = r * r + 1;

    // Clear cage/cap region if guarded, and build obsidian column from y=0..height.
    for dx in -r..=r {
        for dz in -r..=r {
            if dx * dx + dz * dz <= r2_plus_1 {
                for y in 0..spike.height {
                    world.set_block(
                        BlockPos {
                            x: spike.center_x + dx,
                            y,
                            z: spike.center_z + dz,
                        },
                        pal.obsidian,
                    )?;
                }
                for y in spike.height..=(spike.height + 5) {
                    world.set_block(
                        BlockPos {
                            x: spike.center_x + dx,
                            y,
                            z: spike.center_z + dz,
                        },
                        VanillaBlockState::AIR,
                    )?;
                }
            }
        }
    }

    if spike.guarded {
        for dy in 0..=3_i32 {
            for dx in -2..=2_i32 {
                for dz in -2..=2_i32 {
                    let is_wall = dx.abs() == 2 || dz.abs() == 2;
                    let is_roof = dy == 3;
                    if is_wall || is_roof {
                        let north = (is_roof && dz > -2) || (dz == 2) || (dx.abs() == 2 && dz > -2);
                        let south = (is_roof && dz < 2) || (dz == -2) || (dx.abs() == 2 && dz < 2);
                        let west = (is_roof && dx > -2) || (dx == 2) || (dz.abs() == 2 && dx > -2);
                        let east = (is_roof && dx < 2) || (dx == -2) || (dz.abs() == 2 && dx < 2);
                        let bar_state = pal
                            .iron_bars_state(north, south, east, west)
                            .ok_or(WorldError::Unavailable)?;
                        world.set_block(
                            BlockPos {
                                x: spike.center_x + dx,
                                y: spike.height + dy,
                                z: spike.center_z + dz,
                            },
                            bar_state,
                        )?;
                    }
                }
            }
        }
    }

    // Bedrock block directly underneath the EndCrystal.
    world.set_block(
        BlockPos {
            x: spike.center_x,
            y: spike.height,
            z: spike.center_z,
        },
        pal.bedrock,
    )?;

    let crystal_id = entities
        .spawn_entity(
            EntityTypeId::END_CRYSTAL,
            DimensionId::End,
            spike.crystal_entity_pos(),
        )
        .map_err(|_| WorldError::Capacity)?;
    if let Some(ent) = entities.get_mut(crystal_id) {
        ent.kind = EntityKindState::EndCrystal(crate::entities::EndCrystalState {
            beam_target,
            show_bottom: false,
        });
        ent.data.set(
            data_idx::CRYSTAL_SHOW_BOTTOM,
            EntityDataValue::Boolean(false),
        );
        ent.data.set(
            data_idx::CRYSTAL_BEAM_TARGET,
            EntityDataValue::OptionalBlockPos(beam_target),
        );
    }

    Ok(crystal_id)
}

// ---------------------------------------------------------------------------
// 2. Boss Bar State (`0x09` `ClientboundMultiplayer::BossEvent` helper)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BossEventColor {
    Pink = 0,
    Blue = 1,
    Red = 2,
    Green = 3,
    Yellow = 4,
    Purple = 5,
    White = 6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BossEventOverlay {
    Progress = 0,
    Notched6 = 1,
    Notched10 = 2,
    Notched12 = 3,
    Notched20 = 4,
}

/// Wire-ready boss bar update mirroring `ClientboundMultiplayer::BossEvent`.
#[derive(Debug, Clone, PartialEq)]
pub enum BossEventUpdate {
    Add {
        uuid: [u8; 16],
        title: String,
        progress: f32,
        color: BossEventColor,
        overlay: BossEventOverlay,
        darken_screen: bool,
        play_music: bool,
        create_world_fog: bool,
    },
    Remove {
        uuid: [u8; 16],
    },
    UpdateProgress {
        uuid: [u8; 16],
        progress: f32,
    },
    UpdateName {
        uuid: [u8; 16],
        title: String,
    },
    UpdateStyle {
        uuid: [u8; 16],
        color: BossEventColor,
        overlay: BossEventOverlay,
    },
    UpdateProperties {
        uuid: [u8; 16],
        darken_screen: bool,
        play_music: bool,
        create_world_fog: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct BossEventState {
    pub uuid: [u8; 16],
    pub title: String,
    pub progress: f32,
    pub color: BossEventColor,
    pub overlay: BossEventOverlay,
    pub darken_screen: bool,
    pub play_music: bool,
    pub create_world_fog: bool,
    pub visible: bool,
    pending_updates: Vec<BossEventUpdate>,
}

impl BossEventState {
    pub fn ender_dragon(uuid: [u8; 16]) -> Self {
        Self {
            uuid,
            title: "Ender Dragon".to_owned(),
            progress: 1.0,
            color: BossEventColor::Pink,
            overlay: BossEventOverlay::Progress,
            darken_screen: false,
            play_music: true,
            create_world_fog: true,
            visible: false,
            pending_updates: Vec::new(),
        }
    }

    pub fn show(&mut self) {
        if !self.visible {
            self.visible = true;
            self.pending_updates.push(self.to_add_packet());
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.pending_updates
                .push(BossEventUpdate::Remove { uuid: self.uuid });
        }
    }

    pub fn set_health(&mut self, health: f32, max_health: f32) {
        let ratio = if max_health > 0.0 {
            (health / max_health).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (ratio - self.progress).abs() > 1.0e-5 {
            self.progress = ratio;
            if self.visible {
                self.pending_updates.push(BossEventUpdate::UpdateProgress {
                    uuid: self.uuid,
                    progress: ratio,
                });
            }
        }
    }

    #[inline]
    pub fn to_add_packet(&self) -> BossEventUpdate {
        BossEventUpdate::Add {
            uuid: self.uuid,
            title: self.title.clone(),
            progress: self.progress,
            color: self.color,
            overlay: self.overlay,
            darken_screen: self.darken_screen,
            play_music: self.play_music,
            create_world_fog: self.create_world_fog,
        }
    }

    pub fn drain_updates(&mut self) -> Vec<BossEventUpdate> {
        std::mem::take(&mut self.pending_updates)
    }
}

// ---------------------------------------------------------------------------
// 3. Multi-Part `EnderDragon` (200 HP) & All 11 `DragonPhase`s
// ---------------------------------------------------------------------------

/// All 11 vanilla `EnderDragonPhase` IDs (`0..=10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum DragonPhase {
    HoldingPattern = 0,
    StrafePlayer = 1,
    LandingApproach = 2,
    Landing = 3,
    SittingFlaming = 4,
    SittingScanning = 5,
    SittingAttacking = 6,
    ChargingPlayer = 7,
    Takeoff = 8,
    Dying = 9,
    #[default]
    Hovering = 10,
}

impl DragonPhase {
    #[inline]
    pub const fn id(self) -> i32 {
        self as i32
    }

    #[inline]
    pub const fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::HoldingPattern),
            1 => Some(Self::StrafePlayer),
            2 => Some(Self::LandingApproach),
            3 => Some(Self::Landing),
            4 => Some(Self::SittingFlaming),
            5 => Some(Self::SittingScanning),
            6 => Some(Self::SittingAttacking),
            7 => Some(Self::ChargingPlayer),
            8 => Some(Self::Takeoff),
            9 => Some(Self::Dying),
            10 => Some(Self::Hovering),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_sitting(self) -> bool {
        matches!(
            self,
            Self::SittingFlaming | Self::SittingScanning | Self::SittingAttacking
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnderDragonPartKind {
    Head,
    Neck,
    Body,
    Tail1,
    Tail2,
    Tail3,
    Wing1,
    Wing2,
}

impl EnderDragonPartKind {
    pub const ALL: [Self; 8] = [
        Self::Head,
        Self::Neck,
        Self::Body,
        Self::Tail1,
        Self::Tail2,
        Self::Tail3,
        Self::Wing1,
        Self::Wing2,
    ];

    /// Exact vanilla sub-hitbox `(width, height)` (`EnderDragon.java`).
    #[inline]
    pub const fn dimensions(self) -> (f64, f64) {
        match self {
            Self::Head => (1.0, 1.0),
            Self::Neck => (3.0, 3.0),
            Self::Body => (5.0, 3.0),
            Self::Tail1 | Self::Tail2 | Self::Tail3 => (2.0, 2.0),
            Self::Wing1 | Self::Wing2 => (4.0, 2.0),
        }
    }

    /// Damage scaling: `Head` and `Neck` take `1.0x`, all other parts take `0.25x + min(amount, 1.0)`.
    #[inline]
    pub fn scale_damage(self, raw_amount: f32) -> f32 {
        if raw_amount <= 0.0 || !raw_amount.is_finite() {
            return 0.0;
        }
        match self {
            Self::Head | Self::Neck => raw_amount,
            _ => raw_amount * 0.25 + raw_amount.min(1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnderDragonPart {
    pub kind: EnderDragonPartKind,
    pub pos: [f64; 3],
    pub width: f64,
    pub height: f64,
}

impl EnderDragonPart {
    #[inline]
    pub fn aabb(self) -> EntityAabb {
        EntityAabb::from_pos_size(self.pos, self.width, self.height)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnderDragonState {
    pub entity_id: i32,
    pub phase: DragonPhase,
    pub phase_ticks: u32,
    pub tick_count: u32,
    pub sitting_damage_received: f32,
    pub flame_cycles: u8,
    pub death_ticks: u32,
    pub xp_dropped: u32,
    pub nearest_crystal_id: Option<i32>,
    pub target_player_id: Option<i32>,
    pub target_pos: [f64; 3],
    pub patrol_node_index: usize,
    pub history: DragonFlightHistory,
    graph: Option<DragonGraph>,
    route: std::collections::VecDeque<usize>,
    pub fireball_cooldown: u32,
    pub flap_time: f32,
    pub parts: [EnderDragonPart; 8],
    pub rng_state: u64,
}

impl EnderDragonState {
    pub fn new(entity_id: i32, pos: [f64; 3], seed: u64) -> Self {
        let mut state = Self {
            entity_id,
            phase: DragonPhase::HoldingPattern,
            phase_ticks: 0,
            tick_count: 0,
            sitting_damage_received: 0.0,
            flame_cycles: 0,
            death_ticks: 0,
            xp_dropped: 0,
            nearest_crystal_id: None,
            target_player_id: None,
            target_pos: [0.0, 75.0, 0.0],
            patrol_node_index: 0,
            history: DragonFlightHistory::new(pos[1], 0.0),
            graph: None,
            route: Default::default(),
            fireball_cooldown: 0,
            flap_time: 0.0,
            parts: Self::build_parts(pos, 0.0),
            rng_state: splitmix64(seed ^ 0xD2A6_0411),
        };
        state.update_parts(pos, 0.0);
        state
    }

    fn build_parts(origin: [f64; 3], yaw_deg: f32) -> [EnderDragonPart; 8] {
        let yaw_rad = f64::from(yaw_deg).to_radians();
        let fwd_x = -yaw_rad.sin();
        let fwd_z = yaw_rad.cos();
        let right_x = yaw_rad.cos();
        let right_z = yaw_rad.sin();

        let make = |kind: EnderDragonPartKind, offset: [f64; 3]| {
            let (width, height) = kind.dimensions();
            EnderDragonPart {
                kind,
                pos: offset,
                width,
                height,
            }
        };

        [
            make(
                EnderDragonPartKind::Head,
                [
                    origin[0] + fwd_x * 5.5,
                    origin[1] + 0.5,
                    origin[2] + fwd_z * 5.5,
                ],
            ),
            make(
                EnderDragonPartKind::Neck,
                [
                    origin[0] + fwd_x * 3.5,
                    origin[1] + 0.3,
                    origin[2] + fwd_z * 3.5,
                ],
            ),
            make(EnderDragonPartKind::Body, [origin[0], origin[1], origin[2]]),
            make(
                EnderDragonPartKind::Tail1,
                [
                    origin[0] - fwd_x * 4.5,
                    origin[1] + 0.2,
                    origin[2] - fwd_z * 4.5,
                ],
            ),
            make(
                EnderDragonPartKind::Tail2,
                [
                    origin[0] - fwd_x * 6.5,
                    origin[1] + 0.3,
                    origin[2] - fwd_z * 6.5,
                ],
            ),
            make(
                EnderDragonPartKind::Tail3,
                [
                    origin[0] - fwd_x * 8.5,
                    origin[1] + 0.4,
                    origin[2] - fwd_z * 8.5,
                ],
            ),
            make(
                EnderDragonPartKind::Wing1,
                [
                    origin[0] + right_x * 4.5,
                    origin[1] + 2.0,
                    origin[2] + right_z * 4.5,
                ],
            ),
            make(
                EnderDragonPartKind::Wing2,
                [
                    origin[0] - right_x * 4.5,
                    origin[1] + 2.0,
                    origin[2] - right_z * 4.5,
                ],
            ),
        ]
    }

    pub fn update_parts(&mut self, origin: [f64; 3], yaw_deg: f32) {
        self.history.record(origin[1], yaw_deg);
        self.parts = Self::build_parts(origin, yaw_deg);
        let (body_y, body_yaw) = self.history.sample(5);
        let pitch = ((body_y - self.history.sample(10).0) * 10.0).to_radians();
        for (i, length) in [(0, 6.5), (1, 5.5)] {
            let yaw = f64::from(yaw_deg).to_radians();
            let lift = if self.phase.is_sitting() {
                -1.0
            } else {
                origin[1] - body_y
            };
            self.parts[i].pos = [
                origin[0] - yaw.sin() * length * pitch.cos(),
                origin[1] + lift,
                origin[2] + yaw.cos() * length * pitch.cos(),
            ];
        }
        let yaw = f64::from(yaw_deg).to_radians();
        for k in 0..3 {
            let (y, turn) = self.history.sample(12 + 2 * k);
            let trail = yaw + f64::from(turn - body_yaw).to_radians();
            let length = 2.0 * (k + 1) as f64;
            self.parts[3 + k].pos = [
                origin[0] + (1.5 * yaw.sin() + length * trail.sin()) * pitch.cos(),
                origin[1] + y - body_y - (length + 1.5) * pitch.sin() + 1.5,
                origin[2] - (1.5 * yaw.cos() + length * trail.cos()) * pitch.cos(),
            ];
        }
    }

    #[inline]
    pub fn part(&self, kind: EnderDragonPartKind) -> &EnderDragonPart {
        let idx = match kind {
            EnderDragonPartKind::Head => 0,
            EnderDragonPartKind::Neck => 1,
            EnderDragonPartKind::Body => 2,
            EnderDragonPartKind::Tail1 => 3,
            EnderDragonPartKind::Tail2 => 4,
            EnderDragonPartKind::Tail3 => 5,
            EnderDragonPartKind::Wing1 => 6,
            EnderDragonPartKind::Wing2 => 7,
        };
        &self.parts[idx]
    }

    pub fn set_phase(&mut self, next: DragonPhase, dragon_entity: Option<&mut EntityInstance>) {
        if self.phase == next {
            return;
        }
        self.route.clear();
        self.phase = next;
        self.phase_ticks = 0;
        if next.is_sitting()
            && !matches!(
                next,
                DragonPhase::SittingFlaming | DragonPhase::SittingAttacking
            )
        {
            self.sitting_damage_received = 0.0;
        }
        if next == DragonPhase::SittingScanning {
            self.flame_cycles = 0;
        }
        if let Some(ent) = dragon_entity {
            ent.data.set_ender_dragon_phase(next.id());
        }
    }

    fn next_u32(&mut self) -> u32 {
        self.rng_state = splitmix64(self.rng_state);
        (self.rng_state >> 32) as u32
    }

    fn waypoint(
        &mut self,
        world: &dyn WorldAccess,
        pos: [f64; 3],
        outer: bool,
        destination: Option<[f64; 3]>,
    ) -> [f64; 3] {
        let graph = self.graph.get_or_insert_with(|| DragonGraph::new(world));
        if !outer && self.route.iter().any(|&i| i < 12) {
            self.route.clear();
        }
        if self.route.is_empty() {
            let start = graph.closest(pos, outer);
            let goal = destination.map_or_else(
                || {
                    let (offset, count) = if outer { (0, 12) } else { (12, 8) };
                    offset + (self.patrol_node_index + count / 2 + 1) % count
                },
                |target| graph.closest(target, outer),
            );
            self.route = graph.route(start, goal, outer).into();
        }
        let i = self.route.front().copied().unwrap_or(20);
        self.patrol_node_index = i;
        graph.nodes[i]
    }

    /// Applies damage to a specific `EnderDragonPartKind`. Returns actual HP damage dealt.
    pub fn hurt_part(
        &mut self,
        dragon: &mut EntityInstance,
        part: EnderDragonPartKind,
        raw_amount: f32,
        is_projectile: bool,
        events: &mut dyn EntityWorldAccess,
    ) -> f32 {
        if self.phase == DragonPhase::Dying || dragon.health <= 0.0 || dragon.removed {
            return 0.0;
        }
        // Sitting dragon reflects/ignores projectiles.
        if self.phase.is_sitting() && is_projectile {
            return 0.0;
        }
        let scaled = part.scale_damage(raw_amount);
        if scaled <= 0.0 {
            return 0.0;
        }
        let prev_hp = dragon.health;
        let next_hp = (prev_hp - scaled).max(0.0);
        let dealt = prev_hp - next_hp;
        dragon.health = next_hp;
        dragon.data.set_health(next_hp);
        events.emit_sound(dragon.pos, SOUND_ENDER_DRAGON_HURT, 5.0, 1.0);

        if self.phase.is_sitting() {
            self.sitting_damage_received += dealt;
            if self.sitting_damage_received > SITTING_DAMAGE_TAKEOFF_THRESHOLD {
                self.sitting_damage_received = 0.0;
                self.set_phase(DragonPhase::Takeoff, Some(dragon));
            }
        }

        if dragon.health <= 0.0 {
            dragon.health = 0.0;
            dragon.data.set_health(0.0);
            self.death_ticks = 0;
            self.set_phase(DragonPhase::Dying, Some(dragon));
        }

        dealt
    }
}

// ---------------------------------------------------------------------------
// 4. Exit Podium (`EndPodiumFeature`), Dragon Egg, Gateways & Respawn Ritual
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragonRespawnStage {
    Start,
    PreparingToSummonPillars,
    SummoningPillars,
    SummoningDragon,
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DragonRespawnState {
    pub stage: DragonRespawnStage,
    pub stage_ticks: u32,
    pub pillar_index: usize,
    pub crystal_ids: [i32; 4],
}

impl DragonRespawnState {
    pub const fn new(crystal_ids: [i32; 4]) -> Self {
        Self {
            stage: DragonRespawnStage::Start,
            stage_ticks: 0,
            pillar_index: 0,
            crystal_ids,
        }
    }
}

/// Computes the world `(x, 75, z)` position for End gateway index `0..20` (`radius = 96`, `floor()`).
#[inline]
pub fn end_gateway_pos(gateway_index: usize) -> BlockPos {
    let idx = gateway_index % MAX_END_GATEWAYS;
    let angle = 2.0 * (-PI + (PI / 10.0) * (idx as f64));
    BlockPos {
        x: (END_GATEWAY_RADIUS * angle.cos()).floor() as i32,
        y: END_GATEWAY_Y,
        z: (END_GATEWAY_RADIUS * angle.sin()).floor() as i32,
    }
}

/// Generates or updates the End exit portal podium centered at `podium_origin` (`(0, podium_y, 0)`).
/// When `active == true`, fills the interior with `end_portal` blocks; when `false`, fills with `air`.
/// Places `dragon_egg` at `(0, podium_y + 4, 0)` if `place_dragon_egg == true`.
pub fn spawn_exit_portal(
    world: &mut dyn WorldAccess,
    podium_origin: BlockPos,
    active: bool,
    place_dragon_egg: bool,
) -> Result<(), WorldError> {
    let pal = DragonBlockPalette::resolve()?;

    for dx in -4..=4_i32 {
        for dz in -4..=4_i32 {
            let d2 = dx * dx + dz * dz;
            if d2 > 13 {
                // dist > ~3.6
                continue;
            }
            // Floor layer (y - 1): bedrock
            world.set_block(
                BlockPos {
                    x: podium_origin.x + dx,
                    y: podium_origin.y - 1,
                    z: podium_origin.z + dz,
                },
                pal.bedrock,
            )?;

            // Portal level (y): interior (r <= 2.5 -> d2 <= 6) is end_portal or air; rim is bedrock.
            let mid_pos = BlockPos {
                x: podium_origin.x + dx,
                y: podium_origin.y,
                z: podium_origin.z + dz,
            };
            if d2 <= 6 {
                world.set_block(
                    mid_pos,
                    if active {
                        pal.end_portal
                    } else {
                        VanillaBlockState::AIR
                    },
                )?;
            } else {
                world.set_block(mid_pos, pal.bedrock)?;
            }

            // Clear above podium up to y + 5.
            for dy in 1..=5_i32 {
                world.set_block(
                    BlockPos {
                        x: podium_origin.x + dx,
                        y: podium_origin.y + dy,
                        z: podium_origin.z + dz,
                    },
                    VanillaBlockState::AIR,
                )?;
            }
        }
    }

    // Central bedrock pillar (y..=y+3) and 4 cardinal wall torches at y+2.
    for dy in 0..=3_i32 {
        world.set_block(
            BlockPos {
                x: podium_origin.x,
                y: podium_origin.y + dy,
                z: podium_origin.z,
            },
            pal.bedrock,
        )?;
    }

    let torch_offsets = [
        (1, 0, "east"),
        (-1, 0, "west"),
        (0, 1, "south"),
        (0, -1, "north"),
    ];
    for (tx, tz, facing) in torch_offsets {
        let torch_state = pal
            .wall_torch_facing(facing)
            .ok_or(WorldError::Unavailable)?;
        world.set_block(
            BlockPos {
                x: podium_origin.x + tx,
                y: podium_origin.y + 2,
                z: podium_origin.z + tz,
            },
            torch_state,
        )?;
    }

    if place_dragon_egg {
        world.set_block(
            BlockPos {
                x: podium_origin.x,
                y: podium_origin.y + 4,
                z: podium_origin.z,
            },
            pal.dragon_egg,
        )?;
    }

    Ok(())
}

/// Places an `end_gateway` block encased in vanilla `bedrock` top/bottom/corner caps at `center`.
pub fn place_end_gateway_structure(
    world: &mut dyn WorldAccess,
    center: BlockPos,
) -> Result<(), WorldError> {
    let pal = DragonBlockPalette::resolve()?;

    for dx in -1..=1_i32 {
        for dy in -2..=2_i32 {
            for dz in -1..=1_i32 {
                let pos = BlockPos {
                    x: center.x + dx,
                    y: center.y + dy,
                    z: center.z + dz,
                };
                let same_x = dx == 0;
                let same_y = dy == 0;
                let same_z = dz == 0;
                let abs_y_2 = dy.abs() == 2;

                if same_x && same_y && same_z {
                    world.set_block(pos, pal.end_gateway)?;
                    world.set_block_entity(BlockEntityRecord {
                        pos,
                        be_type: pal.end_gateway_be_type,
                        nbt_payload: vec![0x0a, 0x00],
                    })?;
                } else if same_y {
                    world.set_block(pos, VanillaBlockState::AIR)?;
                } else if (abs_y_2 && same_x && same_z) || ((same_x || same_z) && !abs_y_2) {
                    world.set_block(pos, pal.bedrock)?;
                } else {
                    world.set_block(pos, VanillaBlockState::AIR)?;
                }
            }
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 5. `EndCrystal` Healing & Destruction Helpers
// ---------------------------------------------------------------------------

/// Damages or destroys an `EndCrystal` entity. Triggers a `6.0` power explosion and deals
/// `10.0` beam damage to the dragon if this crystal was actively healing it.
pub fn destroy_end_crystal(
    entities: &mut EntityShardManager,
    crystal_id: i32,
    dragon_state: Option<&mut EnderDragonState>,
    events: &mut dyn EntityWorldAccess,
) -> Result<bool, WorldError> {
    let (crystal_pos, is_crystal) = match entities.get(crystal_id) {
        Some(ent) => (ent.pos, ent.type_id == EntityTypeId::END_CRYSTAL),
        None => return Ok(false),
    };
    if !is_crystal {
        return Ok(false);
    }

    entities.remove_entity(crystal_id);
    events.trigger_explosion(crystal_pos, CRYSTAL_EXPLOSION_POWER, false, true)?;

    if let Some(d_state) = dragon_state
        && d_state.nearest_crystal_id == Some(crystal_id)
    {
        d_state.nearest_crystal_id = None;
        let dragon_id = d_state.entity_id;
        if let Some(dragon_ent) = entities.get_mut(dragon_id) {
            d_state.hurt_part(
                dragon_ent,
                EnderDragonPartKind::Head,
                CRYSTAL_BEAM_BREAK_DAMAGE,
                false,
                events,
            );
        }
    }

    Ok(true)
}

// ---------------------------------------------------------------------------
// 6. `EndDragonFight` Orchestrator
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct EndDragonFight {
    pub world_seed: i64,
    pub dragon_killed: bool,
    pub previously_killed: bool,
    pub exit_portal_location: BlockPos,
    pub spikes: [EndSpike; SPIKE_COUNT],
    pub gateways: Vec<usize>,
    pub remaining_gateway_indices: Vec<usize>,
    pub crystals_alive: usize,
    pub dragon: Option<EnderDragonState>,
    pub respawn: Option<DragonRespawnState>,
    pub boss_event: BossEventState,
    pub ticks_since_crystal_scan: u32,
    pub ticks_since_dragon_seen: u32,
}

impl EndDragonFight {
    pub fn new(world_seed: i64) -> Self {
        let spikes = generate_spikes_for_seed(world_seed);
        let mut remaining: Vec<usize> = (0..MAX_END_GATEWAYS).collect();
        // Deterministic shuffle of gateway indices matching vanilla EndDragonFight.
        let mut rng = splitmix64(world_seed as u64);
        for i in (1..remaining.len()).rev() {
            rng = splitmix64(rng);
            let j = (rng as usize) % (i + 1);
            remaining.swap(i, j);
        }

        let mut boss_uuid = [0_u8; 16];
        let s_bytes = (world_seed as u64).to_be_bytes();
        boss_uuid[0..8].copy_from_slice(&s_bytes);
        boss_uuid[8..16].copy_from_slice(&splitmix64(world_seed as u64).to_be_bytes());
        boss_uuid[6] = (boss_uuid[6] & 0x0F) | 0x40;
        boss_uuid[8] = (boss_uuid[8] & 0x3F) | 0x80;

        Self {
            world_seed,
            dragon_killed: false,
            previously_killed: false,
            exit_portal_location: BlockPos {
                x: 0,
                y: DEFAULT_END_PODIUM_Y,
                z: 0,
            },
            spikes,
            gateways: Vec::new(),
            remaining_gateway_indices: remaining,
            crystals_alive: 0,
            dragon: None,
            respawn: None,
            boss_event: BossEventState::ender_dragon(boss_uuid),
            ticks_since_crystal_scan: 0,
            ticks_since_dragon_seen: 0,
        }
    }

    /// Initializes the End arena: generates all 10 `EndSpike` pillars + 10 `EndCrystal`s,
    /// builds the inactive exit portal podium, and spawns the 200 HP `EnderDragon`.
    pub fn initialize_arena(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut EntityShardManager,
    ) -> Result<i32, WorldError> {
        for spike in self.spikes {
            place_end_spike(world, entities, spike, None)?;
        }
        spawn_exit_portal(world, self.exit_portal_location, false, false)?;
        let dragon_id = self.spawn_dragon(entities)?;
        self.crystals_alive = self.count_alive_crystals(entities);
        Ok(dragon_id)
    }

    /// Spawns a fresh 200 HP `EnderDragon` at `(0.5, 128.0, 0.5)` and shows the boss bar.
    pub fn spawn_dragon(&mut self, entities: &mut EntityShardManager) -> Result<i32, WorldError> {
        let pos = [0.5, 128.0, 0.5];
        let dragon_id = entities
            .spawn_entity(EntityTypeId::ENDER_DRAGON, DimensionId::End, pos)
            .map_err(|_| WorldError::Capacity)?;

        let mut d_state = EnderDragonState::new(dragon_id, pos, self.world_seed as u64);
        d_state.phase = DragonPhase::HoldingPattern;

        if let Some(ent) = entities.get_mut(dragon_id) {
            ent.health = DRAGON_MAX_HEALTH;
            ent.max_health = DRAGON_MAX_HEALTH;
            ent.no_gravity = true;
            ent.data.set_health(DRAGON_MAX_HEALTH);
            ent.data
                .set_ender_dragon_phase(DragonPhase::HoldingPattern.id());
        }

        self.dragon = Some(d_state);
        self.dragon_killed = false;
        self.boss_event
            .set_health(DRAGON_MAX_HEALTH, DRAGON_MAX_HEALTH);
        self.boss_event.show();
        Ok(dragon_id)
    }

    pub fn count_alive_crystals(&self, entities: &EntityShardManager) -> usize {
        entities
            .entities()
            .iter()
            .filter(|e| {
                !e.removed
                    && e.dimension == DimensionId::End
                    && e.type_id == EntityTypeId::END_CRYSTAL
            })
            .count()
    }

    /// Damages a dragon hitbox part (`Head`, `Neck`, `Body`, `Tail1..3`, `Wing1..2`).
    pub fn damage_dragon_part(
        &mut self,
        entities: &mut EntityShardManager,
        part: EnderDragonPartKind,
        raw_amount: f32,
        is_projectile: bool,
        events: &mut dyn EntityWorldAccess,
    ) -> f32 {
        let Some(ref mut d_state) = self.dragon else {
            return 0.0;
        };
        let Some(dragon_ent) = entities.get_mut(d_state.entity_id) else {
            return 0.0;
        };
        let dealt = d_state.hurt_part(dragon_ent, part, raw_amount, is_projectile, events);
        self.boss_event
            .set_health(dragon_ent.health, DRAGON_MAX_HEALTH);
        dealt
    }

    /// Damages/destroys an `EndCrystal`, triggering a `6.0` power explosion and `10.0` beam
    /// damage if it was healing the dragon.
    pub fn damage_crystal(
        &mut self,
        entities: &mut EntityShardManager,
        crystal_id: i32,
        events: &mut dyn EntityWorldAccess,
    ) -> Result<bool, WorldError> {
        let destroyed = destroy_end_crystal(entities, crystal_id, self.dragon.as_mut(), events)?;
        if destroyed {
            self.crystals_alive = self.count_alive_crystals(entities);
            if let Some(ref d_state) = self.dragon
                && let Some(dragon_ent) = entities.get(d_state.entity_id)
            {
                self.boss_event
                    .set_health(dragon_ent.health, DRAGON_MAX_HEALTH);
            }
        }
        Ok(destroyed)
    }

    /// Spawns a new `end_gateway` on the `r = 96` ring if fewer than `20` exist.
    pub fn spawn_new_gateway(
        &mut self,
        world: &mut dyn WorldAccess,
    ) -> Result<Option<BlockPos>, WorldError> {
        if self.gateways.len() >= MAX_END_GATEWAYS {
            return Ok(None);
        }
        let Some(gw_idx) = self.remaining_gateway_indices.pop() else {
            return Ok(None);
        };
        let pos = end_gateway_pos(gw_idx);
        place_end_gateway_structure(world, pos)?;
        self.gateways.push(gw_idx);
        Ok(Some(pos))
    }

    /// Checks whether 4 `EndCrystal`s are placed on the 4 cardinal sides of the exit portal
    /// (`(±3, podium_y + 1, 0)` and `(0, podium_y + 1, ±3)`) and initiates `DragonRespawnStage::Start`.
    pub fn try_respawn_dragon(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &EntityShardManager,
    ) -> Result<bool, WorldError> {
        if !self.dragon_killed || self.respawn.is_some() {
            return Ok(false);
        }

        let podium = self.exit_portal_location;
        let cardinal_targets = [
            [
                f64::from(podium.x) + 3.5,
                f64::from(podium.y) + 1.0,
                f64::from(podium.z) + 0.5,
            ],
            [
                f64::from(podium.x) - 2.5,
                f64::from(podium.y) + 1.0,
                f64::from(podium.z) + 0.5,
            ],
            [
                f64::from(podium.x) + 0.5,
                f64::from(podium.y) + 1.0,
                f64::from(podium.z) + 3.5,
            ],
            [
                f64::from(podium.x) + 0.5,
                f64::from(podium.y) + 1.0,
                f64::from(podium.z) - 2.5,
            ],
        ];

        let mut found_ids = [0_i32; 4];
        for (idx, target) in cardinal_targets.iter().enumerate() {
            let matching = entities.entities().iter().find(|e| {
                !e.removed
                    && e.dimension == DimensionId::End
                    && e.type_id == EntityTypeId::END_CRYSTAL
                    && (e.pos[0] - target[0]).abs() <= 1.25
                    && (e.pos[1] - target[1]).abs() <= 1.5
                    && (e.pos[2] - target[2]).abs() <= 1.25
            });
            let Some(crystal) = matching else {
                return Ok(false);
            };
            found_ids[idx] = crystal.id;
        }

        // Close exit portal before summoning pillars and dragon.
        spawn_exit_portal(world, podium, false, false)?;
        self.respawn = Some(DragonRespawnState::new(found_ids));
        Ok(true)
    }

    /// Advances the `EndDragonFight`, dragon AI/phases, crystal healing beams, death animation,
    /// and respawn ritual by one tick.
    pub fn tick(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut EntityShardManager,
        events: &mut dyn EntityWorldAccess,
    ) -> Result<(), WorldError> {
        self.ticks_since_crystal_scan = self.ticks_since_crystal_scan.saturating_add(1);
        if self.ticks_since_crystal_scan >= 20 {
            self.ticks_since_crystal_scan = 0;
            self.crystals_alive = self.count_alive_crystals(entities);
        }

        if self.dragon_killed && self.dragon.is_none() && self.respawn.is_none() {
            self.try_respawn_dragon(world, entities)?;
        }
        // Advance respawn ritual if active.
        if self.respawn.is_some() {
            self.tick_respawn(world, entities, events)?;
        }

        // Advance living/dying dragon if present.
        if self.dragon.is_some() {
            self.tick_dragon(world, entities, events)?;
        }

        Ok(())
    }

    fn tick_respawn(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut EntityShardManager,
        events: &mut dyn EntityWorldAccess,
    ) -> Result<(), WorldError> {
        let Some(mut respawn) = self.respawn.take() else {
            return Ok(());
        };
        let podium = self.exit_portal_location;
        let podium_cx = f64::from(podium.x) + 0.5;
        let podium_cy = f64::from(podium.y) + 1.0;
        let podium_cz = f64::from(podium.z) + 0.5;

        // Every tick during the respawn ritual, verify all 4 ritual EndCrystals are still alive
        // on the exit portal podium. If any ritual crystal is destroyed or missing, abort cleanly
        // and revert respawn state (clear beams, reopen exit portal, leave respawn = None).
        let all_crystals_alive = respawn.crystal_ids.iter().all(|&cid| {
            entities.get(cid).is_some_and(|c| {
                !c.removed
                    && c.dimension == DimensionId::End
                    && c.type_id == EntityTypeId::END_CRYSTAL
                    && (c.pos[0] - podium_cx).abs() <= 4.5
                    && (c.pos[1] - podium_cy).abs() <= 1.5
                    && (c.pos[2] - podium_cz).abs() <= 4.5
            })
        });
        if !all_crystals_alive {
            for ent in entities.entities_mut() {
                if !ent.removed
                    && ent.dimension == DimensionId::End
                    && ent.type_id == EntityTypeId::END_CRYSTAL
                    && let EntityKindState::EndCrystal(ref mut cs) = ent.kind
                    && cs.beam_target.is_some()
                {
                    cs.beam_target = None;
                    ent.data.set(
                        data_idx::CRYSTAL_BEAM_TARGET,
                        EntityDataValue::OptionalBlockPos(None),
                    );
                }
            }
            spawn_exit_portal(world, podium, true, false)?;
            self.crystals_alive = self.count_alive_crystals(entities);
            return Ok(());
        }

        let sky_target = BlockPos { x: 0, y: 128, z: 0 };
        let time = respawn.stage_ticks;
        respawn.stage_ticks = respawn.stage_ticks.saturating_add(1);

        match respawn.stage {
            DragonRespawnStage::Start => {
                for cid in respawn.crystal_ids {
                    if let Some(c) = entities.get_mut(cid) {
                        if let EntityKindState::EndCrystal(ref mut cs) = c.kind {
                            cs.beam_target = Some(sky_target);
                        }
                        c.data.set(
                            data_idx::CRYSTAL_BEAM_TARGET,
                            EntityDataValue::OptionalBlockPos(Some(sky_target)),
                        );
                    }
                }
                respawn.stage = DragonRespawnStage::PreparingToSummonPillars;
                respawn.stage_ticks = 0;
            }
            DragonRespawnStage::PreparingToSummonPillars => {
                if time < 100 {
                    if time == 0 || time == 50 || time == 51 || time == 52 || time >= 95 {
                        events.emit_level_event(
                            sky_target,
                            LEVEL_EVENT_ANIMATION_DRAGON_SUMMON_ROAR,
                            0,
                        );
                    }
                } else {
                    respawn.stage = DragonRespawnStage::SummoningPillars;
                    respawn.stage_ticks = 0;
                    respawn.pillar_index = 0;
                }
            }
            DragonRespawnStage::SummoningPillars => {
                let start_of_beam = time % 40 == 0;
                let end_of_beam = time % 40 == 39;
                if start_of_beam || end_of_beam {
                    let index = (time / 40) as usize;
                    if index < SPIKE_COUNT {
                        let spike = self.spikes[index];
                        if start_of_beam {
                            let pillar_beam = BlockPos {
                                x: spike.center_x,
                                y: spike.height + 1,
                                z: spike.center_z,
                            };
                            for cid in respawn.crystal_ids {
                                if let Some(c) = entities.get_mut(cid) {
                                    if let EntityKindState::EndCrystal(ref mut cs) = c.kind {
                                        cs.beam_target = Some(pillar_beam);
                                    }
                                    c.data.set(
                                        data_idx::CRYSTAL_BEAM_TARGET,
                                        EntityDataValue::OptionalBlockPos(Some(pillar_beam)),
                                    );
                                }
                            }
                            respawn.pillar_index = index + 1;
                        } else {
                            for dx in -10..=10 {
                                for dy in -10..=10 {
                                    for dz in -10..=10 {
                                        let bp = BlockPos {
                                            x: spike.center_x + dx,
                                            y: spike.height + dy,
                                            z: spike.center_z + dz,
                                        };
                                        if world.geometry().contains_y(bp.y) {
                                            let _ = world.set_block(bp, VanillaBlockState::AIR);
                                        }
                                    }
                                }
                            }
                            let existing_ids: Vec<i32> = entities
                                .entities()
                                .iter()
                                .filter(|e| {
                                    !e.removed
                                        && e.type_id == EntityTypeId::END_CRYSTAL
                                        && (e.pos[0] - f64::from(spike.center_x)).abs() <= 2.0
                                        && (e.pos[2] - f64::from(spike.center_z)).abs() <= 2.0
                                })
                                .map(|e| e.id)
                                .collect();
                            for eid in existing_ids {
                                entities.remove_entity(eid);
                            }
                            events.trigger_explosion(
                                [
                                    f64::from(spike.center_x) + 0.5,
                                    f64::from(spike.height),
                                    f64::from(spike.center_z) + 0.5,
                                ],
                                5.0,
                                false,
                                true,
                            )?;
                            place_end_spike(world, entities, spike, Some(sky_target))?;
                        }
                    } else if start_of_beam {
                        respawn.stage = DragonRespawnStage::SummoningDragon;
                        respawn.stage_ticks = 0;
                    }
                }
            }
            DragonRespawnStage::SummoningDragon => {
                if time >= 100 {
                    for cid in respawn.crystal_ids {
                        if let Some(c) = entities.get(cid) {
                            let cpos = c.pos;
                            entities.remove_entity(cid);
                            events.trigger_explosion(
                                cpos,
                                CRYSTAL_EXPLOSION_POWER,
                                false,
                                false,
                            )?;
                        }
                    }
                    // Clear beam targets on all spike crystals.
                    for ent in entities.entities_mut() {
                        if !ent.removed
                            && ent.type_id == EntityTypeId::END_CRYSTAL
                            && let EntityKindState::EndCrystal(ref mut cs) = ent.kind
                        {
                            cs.beam_target = None;
                            ent.data.set(
                                data_idx::CRYSTAL_BEAM_TARGET,
                                EntityDataValue::OptionalBlockPos(None),
                            );
                        }
                    }
                    self.spawn_dragon(entities)?;
                    self.crystals_alive = self.count_alive_crystals(entities);
                    respawn.stage = DragonRespawnStage::End;
                    respawn.stage_ticks = 0;
                } else if time >= 80 {
                    events.emit_level_event(
                        sky_target,
                        LEVEL_EVENT_ANIMATION_DRAGON_SUMMON_ROAR,
                        0,
                    );
                } else if time == 0 {
                    for cid in respawn.crystal_ids {
                        if let Some(c) = entities.get_mut(cid) {
                            if let EntityKindState::EndCrystal(ref mut cs) = c.kind {
                                cs.beam_target = Some(sky_target);
                            }
                            c.data.set(
                                data_idx::CRYSTAL_BEAM_TARGET,
                                EntityDataValue::OptionalBlockPos(Some(sky_target)),
                            );
                        }
                    }
                } else if time < 5 {
                    events.emit_level_event(
                        sky_target,
                        LEVEL_EVENT_ANIMATION_DRAGON_SUMMON_ROAR,
                        0,
                    );
                }
            }
            DragonRespawnStage::End => {}
        }

        if respawn.stage != DragonRespawnStage::End {
            self.respawn = Some(respawn);
        }
        Ok(())
    }

    fn tick_dragon(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut EntityShardManager,
        events: &mut dyn EntityWorldAccess,
    ) -> Result<(), WorldError> {
        let Some(mut d_state) = self.dragon.take() else {
            return Ok(());
        };
        let Some(dragon_snapshot) = entities.get(d_state.entity_id).cloned() else {
            self.boss_event.hide();
            return Ok(());
        };
        if dragon_snapshot.removed {
            self.boss_event.hide();
            return Ok(());
        }

        let mut dragon_pos = dragon_snapshot.pos;
        let mut dragon_yaw = dragon_snapshot.yaw;
        let mut dragon_health = dragon_snapshot.health;
        d_state.tick_count = d_state.tick_count.saturating_add(1);

        // Check EndCrystal healing beam (`EnderDragon.checkCrystals`: global `tickCount % 10 == 0` heal
        // and `1/10` crystal scan).
        if d_state.phase != DragonPhase::Dying && dragon_health > 0.0 {
            if let Some(cid) = d_state.nearest_crystal_id {
                let alive_crystal = entities.get(cid).is_some_and(|c| {
                    !c.removed
                        && c.dimension == DimensionId::End
                        && c.type_id == EntityTypeId::END_CRYSTAL
                });
                if !alive_crystal {
                    d_state.nearest_crystal_id = None;
                } else {
                    let target_block = BlockPos {
                        x: dragon_pos[0].floor() as i32,
                        y: dragon_pos[1].floor() as i32,
                        z: dragon_pos[2].floor() as i32,
                    };
                    if let Some(c) = entities.get_mut(cid) {
                        if let EntityKindState::EndCrystal(ref mut cs) = c.kind {
                            cs.beam_target = Some(target_block);
                        }
                        c.data.set(
                            data_idx::CRYSTAL_BEAM_TARGET,
                            EntityDataValue::OptionalBlockPos(Some(target_block)),
                        );
                    }
                    if d_state.tick_count % CRYSTAL_HEAL_INTERVAL_TICKS == 0
                        && dragon_health < DRAGON_MAX_HEALTH
                    {
                        dragon_health =
                            (dragon_health + CRYSTAL_HEAL_AMOUNT).min(DRAGON_MAX_HEALTH);
                    }
                }
            }

            if d_state.next_u32() % 10 == 0 {
                let prev_crystal = d_state.nearest_crystal_id;
                let mut best_crystal: Option<(f64, i32)> = None;
                for ent in entities.entities() {
                    if !ent.removed
                        && ent.dimension == DimensionId::End
                        && ent.type_id == EntityTypeId::END_CRYSTAL
                    {
                        let dx = ent.pos[0] - dragon_pos[0];
                        let dy = ent.pos[1] - dragon_pos[1];
                        let dz = ent.pos[2] - dragon_pos[2];
                        let d2 = dx * dx + dy * dy + dz * dz;
                        if d2 <= CRYSTAL_HEAL_RADIUS * CRYSTAL_HEAL_RADIUS
                            && best_crystal.is_none_or(|(bd2, _)| d2 < bd2)
                        {
                            best_crystal = Some((d2, ent.id));
                        }
                    }
                }
                let new_crystal = best_crystal.map(|(_, id)| id);
                if prev_crystal != new_crystal
                    && let Some(old_id) = prev_crystal
                    && let Some(old_c) = entities.get_mut(old_id)
                    && let EntityKindState::EndCrystal(ref mut cs) = old_c.kind
                {
                    cs.beam_target = None;
                    old_c.data.set(
                        data_idx::CRYSTAL_BEAM_TARGET,
                        EntityDataValue::OptionalBlockPos(None),
                    );
                }
                d_state.nearest_crystal_id = new_crystal;
                if let Some(cid) = new_crystal {
                    let target_block = BlockPos {
                        x: dragon_pos[0].floor() as i32,
                        y: dragon_pos[1].floor() as i32,
                        z: dragon_pos[2].floor() as i32,
                    };
                    if let Some(c) = entities.get_mut(cid) {
                        if let EntityKindState::EndCrystal(ref mut cs) = c.kind {
                            cs.beam_target = Some(target_block);
                        }
                        c.data.set(
                            data_idx::CRYSTAL_BEAM_TARGET,
                            EntityDataValue::OptionalBlockPos(Some(target_block)),
                        );
                    }
                }
            }
        }

        // Locate nearest alive player in the End for targeting.
        let nearest_player = entities
            .entities()
            .iter()
            .filter(|e| {
                !e.removed && e.dimension == DimensionId::End && e.type_id == EntityTypeId::PLAYER
            })
            .map(|e| {
                let dx = e.pos[0] - dragon_pos[0];
                let dy = e.pos[1] - dragon_pos[1];
                let dz = e.pos[2] - dragon_pos[2];
                (dx * dx + dy * dy + dz * dz, e.id, e.pos)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));

        d_state.phase_ticks = d_state.phase_ticks.saturating_add(1);
        d_state.fireball_cooldown = d_state.fireball_cooldown.saturating_sub(1);
        d_state.flap_time = (d_state.flap_time + 0.05) % 1.0;

        let podium_top = [
            f64::from(self.exit_portal_location.x) + 0.5,
            f64::from(self.exit_portal_location.y) + 1.0,
            f64::from(self.exit_portal_location.z) + 0.5,
        ];

        let mut finish_death = false;
        let mut spawn_fireball: Option<([f64; 3], [f64; 3])> = None;
        let mut spawn_breath_cloud: Option<[f64; 3]> = None;

        match d_state.phase {
            DragonPhase::HoldingPattern => {
                let wp = d_state.waypoint(world, dragon_pos, self.crystals_alive > 0, None);
                let dist = move_toward(&mut dragon_pos, &mut dragon_yaw, wp, 0.85);
                if dist < 4.0 {
                    d_state.route.pop_front();
                    let roll = d_state.next_u32() % 10;
                    if roll < 2 {
                        d_state.set_phase(DragonPhase::LandingApproach, None);
                    } else if let Some((d2, pid, ppos)) = nearest_player
                        && d2 <= DRAGON_STRAFE_RANGE * DRAGON_STRAFE_RANGE
                        && roll < 6
                    {
                        d_state.target_player_id = Some(pid);
                        d_state.target_pos = ppos;
                        d_state.set_phase(DragonPhase::StrafePlayer, None);
                    }
                }
            }
            DragonPhase::StrafePlayer => {
                if let Some((_, pid, ppos)) = nearest_player {
                    d_state.target_player_id = Some(pid);
                    d_state.target_pos = ppos;
                }
                let strafe_target = [
                    d_state.target_pos[0],
                    (d_state.target_pos[1] + 12.0).max(72.0),
                    d_state.target_pos[2],
                ];
                let dist = move_toward(&mut dragon_pos, &mut dragon_yaw, strafe_target, 0.9);
                if dist <= DRAGON_STRAFE_RANGE && d_state.fireball_cooldown == 0 {
                    let head = d_state.part(EnderDragonPartKind::Head).pos;
                    let dx = d_state.target_pos[0] - head[0];
                    let dy = d_state.target_pos[1] + 1.0 - head[1];
                    let dz = d_state.target_pos[2] - head[2];
                    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0e-5);
                    spawn_fireball = Some((head, [dx / len * 1.2, dy / len * 1.2, dz / len * 1.2]));
                    d_state.fireball_cooldown = DRAGON_FIREBALL_COOLDOWN_TICKS;
                    d_state.set_phase(DragonPhase::HoldingPattern, None);
                } else if d_state.phase_ticks > 200 {
                    d_state.set_phase(DragonPhase::HoldingPattern, None);
                }
            }
            DragonPhase::LandingApproach => {
                let approach =
                    d_state.waypoint(world, dragon_pos, self.crystals_alive > 0, Some(podium_top));
                let dist = move_toward(&mut dragon_pos, &mut dragon_yaw, approach, 0.9);
                if dist < 4.0 {
                    d_state.route.pop_front();
                }
                if d_state.route.is_empty() || d_state.phase_ticks > 200 {
                    d_state.set_phase(DragonPhase::Landing, None);
                }
            }
            DragonPhase::Landing => {
                let dist = move_toward(&mut dragon_pos, &mut dragon_yaw, podium_top, 0.75);
                if dist < 1.5 || d_state.phase_ticks > 160 {
                    dragon_pos = podium_top;
                    d_state.set_phase(DragonPhase::SittingScanning, None);
                }
            }
            DragonPhase::SittingScanning => {
                if let Some((d2, pid, ppos)) = nearest_player {
                    let dx = ppos[0] - dragon_pos[0];
                    let dz = ppos[2] - dragon_pos[2];
                    dragon_yaw = (-dx).atan2(dz).to_degrees() as f32;
                    if d2 <= 20.0 * 20.0 && d_state.phase_ticks >= 20 {
                        d_state.target_player_id = Some(pid);
                        d_state.target_pos = ppos;
                        d_state.set_phase(DragonPhase::SittingAttacking, None);
                    } else if d_state.phase_ticks >= SITTING_SCAN_TICKS {
                        if d2 <= 150.0 * 150.0 {
                            d_state.target_player_id = Some(pid);
                            d_state.target_pos = ppos;
                            d_state.set_phase(DragonPhase::ChargingPlayer, None);
                        } else {
                            d_state.set_phase(DragonPhase::Takeoff, None);
                        }
                    }
                } else if d_state.phase_ticks >= SITTING_SCAN_TICKS {
                    d_state.set_phase(DragonPhase::Takeoff, None);
                }
            }
            DragonPhase::SittingAttacking => {
                if d_state.phase_ticks == 1 {
                    events.emit_sound(dragon_pos, SOUND_ENDER_DRAGON_GROWL, 5.0, 1.0);
                }
                if d_state.phase_ticks >= SITTING_ATTACK_TICKS {
                    d_state.set_phase(DragonPhase::SittingFlaming, None);
                }
            }
            DragonPhase::SittingFlaming => {
                if d_state.phase_ticks % 25 == 10 {
                    let head = d_state.part(EnderDragonPartKind::Head).pos;
                    spawn_breath_cloud = Some([head[0], podium_top[1], head[2]]);
                }
                if d_state.phase_ticks >= SITTING_FLAME_TICKS {
                    d_state.flame_cycles = d_state.flame_cycles.saturating_add(1);
                    if d_state.flame_cycles >= SITTING_MAX_FLAME_CYCLES {
                        d_state.set_phase(DragonPhase::Takeoff, None);
                    } else {
                        d_state.set_phase(DragonPhase::SittingScanning, None);
                    }
                }
            }
            DragonPhase::ChargingPlayer => {
                let dist = move_toward(&mut dragon_pos, &mut dragon_yaw, d_state.target_pos, 1.8);
                if dist < 3.0 || d_state.phase_ticks >= 120 {
                    d_state.set_phase(DragonPhase::HoldingPattern, None);
                }
            }
            DragonPhase::Takeoff => {
                let ascend = [
                    dragon_pos[0] + 20.0,
                    podium_top[1] + 26.0,
                    dragon_pos[2] + 20.0,
                ];
                let dist = move_toward(&mut dragon_pos, &mut dragon_yaw, ascend, 1.0);
                if dist < 4.0 || d_state.phase_ticks >= 100 {
                    d_state.set_phase(DragonPhase::HoldingPattern, None);
                }
            }
            DragonPhase::Dying => {
                d_state.death_ticks = d_state.death_ticks.saturating_add(1);
                if d_state.death_ticks == 1 {
                    events.emit_sound(dragon_pos, SOUND_ENDER_DRAGON_DEATH, 5.0, 1.0);
                    events.emit_level_event(
                        self.exit_portal_location,
                        LEVEL_EVENT_SOUND_DRAGON_DEATH,
                        0,
                    );
                }
                let hover_target = [podium_top[0], podium_top[1] + 10.0, podium_top[2]];
                let _ = move_toward(&mut dragon_pos, &mut dragon_yaw, hover_target, 0.35);

                // Drop XP across ticks 155..=200 matching vanilla `EnderDragon.tickDeath`:
                // `floor(xp * 0.08)` every 5 ticks for `150 < deathTime <= 200` + `floor(xp * 0.20)` at `>= 200`.
                let total_xp = if self.previously_killed {
                    DRAGON_SUBSEQUENT_KILL_XP
                } else {
                    DRAGON_FIRST_KILL_XP
                };
                if d_state.death_ticks > 150
                    && d_state.death_ticks <= DRAGON_DEATH_TICKS
                    && d_state.death_ticks % 5 == 0
                {
                    let chunk = ((total_xp as f32) * 0.08).floor() as u32;
                    if chunk > 0 {
                        let _ = events.spawn_xp_orb(dragon_pos, chunk);
                        d_state.xp_dropped = d_state.xp_dropped.saturating_add(chunk);
                    }
                }
                if d_state.death_ticks >= DRAGON_DEATH_TICKS {
                    let final_chunk = ((total_xp as f32) * 0.20).floor() as u32;
                    if final_chunk > 0 {
                        let _ = events.spawn_xp_orb(dragon_pos, final_chunk);
                        d_state.xp_dropped = d_state.xp_dropped.saturating_add(final_chunk);
                    }
                    finish_death = true;
                }
            }
            DragonPhase::Hovering => {}
        }

        // Spawn dragon fireball if triggered.
        if let Some((origin, vel)) = spawn_fireball {
            events.emit_sound(dragon_pos, SOUND_ENDER_DRAGON_SHOOT, 5.0, 1.0);
            if let Ok(fb_id) =
                entities.spawn_entity(EntityTypeId::DRAGON_FIREBALL, DimensionId::End, origin)
                && let Some(fb) = entities.get_mut(fb_id)
            {
                fb.vel = vel;
                fb.no_gravity = true;
                if let EntityKindState::Projectile(ref mut proj) = fb.kind {
                    proj.kind = ProjectileKind::DragonFireball;
                    proj.owner_id = Some(d_state.entity_id);
                }
            }
        }

        // Spawn dragon breath AreaEffectCloud if triggered.
        if let Some(cloud_pos) = spawn_breath_cloud
            && let Ok(cloud_id) =
                entities.spawn_entity(EntityTypeId::AREA_EFFECT_CLOUD, DimensionId::End, cloud_pos)
        {
            if let Some(cloud) = entities.get_mut(cloud_id) {
                cloud.no_gravity = true;
                cloud.kind =
                    EntityKindState::AreaEffectCloud(crate::entities::AreaEffectCloudState {
                        extra_effects: Vec::new(),
                        radius: 5.0,
                        duration: 200,
                        wait_time: 10,
                        effect_id: u16::from(EffectId::INSTANT_DAMAGE.0),
                        amplifier: 1,
                    });
            }
            entities.set_cloud_extra(cloud_id, Some(d_state.entity_id), (7.0 - 5.0) / 200.0, 10);
        }

        d_state.update_parts(dragon_pos, dragon_yaw);

        // Contact damage/knockback & non-#dragon_immune block destruction while alive.
        if d_state.phase != DragonPhase::Dying && dragon_health > 0.0 {
            let world_tick = world.world_tick();
            dragon_contact_combat(&d_state, entities, world_tick);
            let mut any_destroyed = false;
            for part_kind in [
                EnderDragonPartKind::Head,
                EnderDragonPartKind::Neck,
                EnderDragonPartKind::Body,
            ] {
                let aabb = d_state.part(part_kind).aabb();
                if dragon_destroy_blocks_in_aabb(world, &aabb) {
                    any_destroyed = true;
                }
            }
            if any_destroyed {
                events.emit_level_event(
                    BlockPos {
                        x: dragon_pos[0].floor() as i32,
                        y: dragon_pos[1].floor() as i32,
                        z: dragon_pos[2].floor() as i32,
                    },
                    LEVEL_EVENT_PARTICLE_DRAGON_BLOCK_BREAK,
                    0,
                );
            }
        }

        if let Some(ent) = entities.get_mut(d_state.entity_id) {
            ent.pos = dragon_pos;
            ent.yaw = dragon_yaw;
            ent.health = dragon_health;
            ent.data.set_health(dragon_health);
            ent.data.set_ender_dragon_phase(d_state.phase.id());
        }
        self.boss_event.set_health(dragon_health, DRAGON_MAX_HEALTH);

        if finish_death {
            let dragon_id = d_state.entity_id;
            entities.remove_entity(dragon_id);
            let first_kill = !self.previously_killed;
            spawn_exit_portal(world, self.exit_portal_location, true, first_kill)?;
            if let Some(gw_pos) = self.spawn_new_gateway(world)? {
                events.emit_level_event(gw_pos, LEVEL_EVENT_ANIMATION_END_GATEWAY_SPAWN, 0);
            }
            self.dragon_killed = true;
            self.previously_killed = true;
            self.boss_event.hide();
            self.dragon = None;
        } else {
            self.dragon = Some(d_state);
        }

        Ok(())
    }
}

fn move_toward(pos: &mut [f64; 3], yaw_deg: &mut f32, target: [f64; 3], speed: f64) -> f64 {
    let dx = target[0] - pos[0];
    let dy = target[1] - pos[1];
    let dz = target[2] - pos[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist > 1.0e-5 {
        *yaw_deg = (-dx).atan2(dz).to_degrees() as f32;
        let step = speed.min(dist);
        pos[0] += (dx / dist) * step;
        pos[1] += (dy / dist) * step;
        pos[2] += (dz / dist) * step;
    }
    dist
}

#[inline]
pub fn is_dragon_immune_block(state: VanillaBlockState) -> bool {
    let Some(bid) = state_to_block(state) else {
        return false;
    };
    let Some(meta) = blocks::block_meta(bid) else {
        return false;
    };
    matches!(
        meta.name,
        "barrier"
            | "bedrock"
            | "end_portal"
            | "end_portal_frame"
            | "end_gateway"
            | "command_block"
            | "repeating_command_block"
            | "chain_command_block"
            | "structure_block"
            | "jigsaw"
            | "moving_piston"
            | "obsidian"
            | "crying_obsidian"
            | "end_stone"
            | "iron_bars"
            | "respawn_anchor"
            | "reinforced_deepslate"
            | "test_block"
            | "test_instance_block"
    )
}

#[inline]
fn is_dragon_transparent_block(state: VanillaBlockState) -> bool {
    let Some(bid) = state_to_block(state) else {
        return false;
    };
    let Some(meta) = blocks::block_meta(bid) else {
        return false;
    };
    matches!(meta.name, "light" | "fire" | "soul_fire")
}

/// Destroys non-air, non-`#dragon_transparent`, non-`#dragon_immune` blocks overlapping `aabb`.
/// Returns `true` if at least one block was destroyed (`EnderDragon.checkWalls`).
pub fn dragon_destroy_blocks_in_aabb(world: &mut dyn WorldAccess, aabb: &EntityAabb) -> bool {
    let x0 = aabb.min[0].floor() as i32;
    let y0 = aabb.min[1].floor() as i32;
    let z0 = aabb.min[2].floor() as i32;
    let x1 = aabb.max[0].floor() as i32;
    let y1 = aabb.max[1].floor() as i32;
    let z1 = aabb.max[2].floor() as i32;
    let mut destroyed = false;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                let bp = BlockPos { x, y, z };
                let Ok(st) = world.get_block(bp) else {
                    continue;
                };
                if blocks::is_air(st)
                    || is_dragon_transparent_block(st)
                    || is_dragon_immune_block(st)
                {
                    continue;
                }
                if world.set_block(bp, VanillaBlockState::AIR).is_ok() {
                    destroyed = true;
                }
            }
        }
    }
    destroyed
}

fn inflate_move_aabb(aabb: &EntityAabb, ix: f64, iy: f64, iz: f64, dy: f64) -> EntityAabb {
    EntityAabb {
        min: [aabb.min[0] - ix, aabb.min[1] - iy + dy, aabb.min[2] - iz],
        max: [aabb.max[0] + ix, aabb.max[1] + iy + dy, aabb.max[2] + iz],
    }
}

/// Applies MC 26.3 Ender Dragon wing/body knockback (`5.0` damage when airborne + strong push)
/// and head/neck bite damage (`10.0` damage) against living entities in the End.
pub fn dragon_contact_combat(
    d_state: &EnderDragonState,
    entities: &mut EntityShardManager,
    world_tick: u64,
) {
    let body_aabb = d_state.part(EnderDragonPartKind::Body).aabb();
    let xm = (body_aabb.min[0] + body_aabb.max[0]) * 0.5;
    let zm = (body_aabb.min[2] + body_aabb.max[2]) * 0.5;

    let wing1_box = inflate_move_aabb(
        &d_state.part(EnderDragonPartKind::Wing1).aabb(),
        4.0,
        2.0,
        4.0,
        -2.0,
    );
    let wing2_box = inflate_move_aabb(
        &d_state.part(EnderDragonPartKind::Wing2).aabb(),
        4.0,
        2.0,
        4.0,
        -2.0,
    );
    let head_box = inflate_move_aabb(
        &d_state.part(EnderDragonPartKind::Head).aabb(),
        1.0,
        1.0,
        1.0,
        0.0,
    );
    let neck_box = inflate_move_aabb(
        &d_state.part(EnderDragonPartKind::Neck).aabb(),
        1.0,
        1.0,
        1.0,
        0.0,
    );

    let is_sitting = d_state.phase.is_sitting();
    for ent in entities.entities_mut() {
        if ent.removed
            || ent.id == d_state.entity_id
            || ent.dimension != DimensionId::End
            || !ent.is_alive()
            || ent.max_health <= 0.0
            || ent.type_id == EntityTypeId::ENDER_DRAGON
        {
            continue;
        }
        if !matches!(
            ent.kind,
            EntityKindState::Player { .. } | EntityKindState::Mob(_) | EntityKindState::Mount(_)
        ) {
            continue;
        }
        let ea = ent.aabb();
        let hit_wing_or_body =
            ea.intersects(&wing1_box) || ea.intersects(&wing2_box) || ea.intersects(&body_aabb);
        let hit_head_or_neck = ea.intersects(&head_box) || ea.intersects(&neck_box);

        if hit_wing_or_body {
            let xd = ent.pos[0] - xm;
            let zd = ent.pos[2] - zm;
            let dd = (xd * xd + zd * zd).max(0.1);
            ent.vel[0] += (xd / dd) * 4.0;
            ent.vel[1] += 0.2;
            ent.vel[2] += (zd / dd) * 4.0;
            ent.on_ground = false;
            if !is_sitting {
                let _ = ent.apply_damage(5.0, None, world_tick);
            }
        }
        if hit_head_or_neck {
            let _ = ent.apply_damage(10.0, Some([xm, body_aabb.min[1], zm]), world_tick);
        }
        if ent.health <= 0.0 {
            ent.removed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{VanillaItemId, blocks::state_to_block};
    use std::collections::HashMap;

    struct EndTestWorld {
        blocks: HashMap<BlockPos, VanillaBlockState>,
        block_entities: HashMap<BlockPos, BlockEntityRecord>,
    }

    impl EndTestWorld {
        fn new() -> Self {
            Self {
                blocks: HashMap::new(),
                block_entities: HashMap::new(),
            }
        }
    }

    impl WorldAccess for EndTestWorld {
        fn dimension(&self) -> DimensionId {
            DimensionId::End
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

        fn get_block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
            self.block_entities.get(&pos)
        }

        fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), WorldError> {
            self.block_entities.insert(record.pos, record);
            Ok(())
        }

        fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord> {
            self.block_entities.remove(&pos)
        }
    }

    #[derive(Default)]
    struct EndTestEvents {
        xp_orbs: Vec<([f64; 3], u32)>,
        explosions: Vec<([f64; 3], f32, bool, bool)>,
        sounds: Vec<u16>,
        level_events: Vec<u32>,
    }

    impl EntityWorldAccess for EndTestEvents {
        fn spawn_item(
            &mut self,
            _pos: [f64; 3],
            _item: VanillaItemId,
            _count: u8,
        ) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn spawn_xp_orb(&mut self, pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
            self.xp_orbs.push((pos, amount));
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
            pos: [f64; 3],
            power: f32,
            fire: bool,
            break_blocks: bool,
        ) -> Result<(), WorldError> {
            self.explosions.push((pos, power, fire, break_blocks));
            Ok(())
        }

        fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}

        fn emit_sound(&mut self, _pos: [f64; 3], sound_id: u16, _volume: f32, _pitch: f32) {
            self.sounds.push(sound_id);
        }

        fn emit_level_event(&mut self, _pos: BlockPos, event_id: u32, _data: i32) {
            self.level_events.push(event_id);
        }
    }

    #[test]
    fn spikes_layout_crystals_and_beam_healing() -> Result<(), String> {
        let mut world = EndTestWorld::new();
        let mut entities = EntityShardManager::new();
        let mut events = EndTestEvents::default();
        let mut fight = EndDragonFight::new(123456789);
        let dragon_id = fight
            .initialize_arena(&mut world, &mut entities)
            .map_err(|e| format!("{e:?}"))?;

        assert_eq!(fight.spikes.len(), 10);
        assert_eq!(fight.crystals_alive, 10);
        let guarded_count = fight.spikes.iter().filter(|s| s.guarded).count();
        assert_eq!(guarded_count, 2);
        for s in fight.spikes {
            assert!((SPIKE_MIN_HEIGHT..=SPIKE_MAX_HEIGHT).contains(&s.height));
            assert!((SPIKE_MIN_RADIUS..=SPIKE_MAX_RADIUS).contains(&s.radius));
            let r_dist = ((s.center_x * s.center_x + s.center_z * s.center_z) as f64).sqrt();
            assert!((r_dist - SPIKE_RING_RADIUS).abs() <= 1.5);
        }

        // Verify bedrock top & iron bars on guarded spike.
        let guarded = fight
            .spikes
            .iter()
            .find(|s| s.guarded)
            .ok_or("missing guarded spike")?;
        let bedrock_id = block_from_name("bedrock").ok_or("bedrock")?;
        let bars_id = block_from_name("iron_bars").ok_or("iron_bars")?;
        assert_eq!(
            state_to_block(
                world
                    .get_block(BlockPos {
                        x: guarded.center_x,
                        y: guarded.height,
                        z: guarded.center_z,
                    })
                    .map_err(|e| format!("{e:?}"))?
            ),
            Some(bedrock_id)
        );
        assert_eq!(
            state_to_block(
                world
                    .get_block(BlockPos {
                        x: guarded.center_x + 2,
                        y: guarded.height + 1,
                        z: guarded.center_z,
                    })
                    .map_err(|e| format!("{e:?}"))?
            ),
            Some(bars_id)
        );

        // Move dragon near spike 0 crystal (< 32 blocks), damage dragon, verify +1 HP on global tick_count % 10 == 0.
        let c_pos = fight.spikes[0].crystal_entity_pos();
        if let Some(d_ent) = entities.get_mut(dragon_id) {
            d_ent.pos = [c_pos[0], c_pos[1] + 5.0, c_pos[2]];
            d_ent.health = 150.0;
        }
        for _ in 0..40 {
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        let healed_hp = entities.get(dragon_id).ok_or("missing dragon")?.health;
        assert!(healed_hp > 150.0);

        // Destroy the tethered crystal -> power 6.0 explosion & 10.0 beam damage.
        let tethered_id = fight
            .dragon
            .as_ref()
            .and_then(|d| d.nearest_crystal_id)
            .ok_or("expected tethered crystal")?;
        let hp_before = entities.get(dragon_id).ok_or("missing dragon")?.health;
        let destroyed = fight
            .damage_crystal(&mut entities, tethered_id, &mut events)
            .map_err(|e| format!("{e:?}"))?;
        assert!(destroyed);
        assert_eq!(fight.crystals_alive, 9);
        assert!(events.explosions.iter().any(|e| (e.1 - 6.0).abs() < 1e-4));
        let hp_after = entities.get(dragon_id).ok_or("missing dragon")?.health;
        assert!((hp_before - hp_after - 10.0).abs() < 1e-4);
        Ok(())
    }

    #[test]
    fn dragon_parts_all_11_phases_death_and_respawn_ritual() -> Result<(), String> {
        let mut world = EndTestWorld::new();
        let mut entities = EntityShardManager::new();
        let mut events = EndTestEvents::default();
        let mut fight = EndDragonFight::new(987654321);
        fight
            .initialize_arena(&mut world, &mut entities)
            .map_err(|e| format!("{e:?}"))?;

        // Check all 11 DragonPhase IDs round-trip.
        for id in 0..=10 {
            let phase = DragonPhase::from_id(id).ok_or("invalid phase id")?;
            assert_eq!(phase.id(), id);
        }

        // Check multi-part hitbox scaling: Head & Neck 1.0x, Body 0.25x + 1.
        let neck_dmg = fight.damage_dragon_part(
            &mut entities,
            EnderDragonPartKind::Neck,
            10.0,
            false,
            &mut events,
        );
        assert!((neck_dmg - 10.0).abs() < 1e-4);
        let body_dmg = fight.damage_dragon_part(
            &mut entities,
            EnderDragonPartKind::Body,
            20.0,
            false,
            &mut events,
        );
        assert!((body_dmg - 6.0).abs() < 1e-4); // 20*0.25 + 1 = 6.0

        // BossBar update emitted.
        fight.boss_event.show();
        let updates = fight.boss_event.drain_updates();
        assert!(!updates.is_empty());

        // StrafePlayer fires DragonFireball; SittingFlaming spawns AreaEffectCloud.
        if let Some(ref mut d) = fight.dragon {
            d.set_phase(DragonPhase::StrafePlayer, None);
            d.fireball_cooldown = 0;
        }
        let _pid = entities.spawn_player([1; 16], DimensionId::End, [10.0, 65.0, 10.0]);
        fight
            .tick(&mut world, &mut entities, &mut events)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            entities
                .entities()
                .iter()
                .any(|e| !e.removed && e.type_id == EntityTypeId::DRAGON_FIREBALL)
        );

        if let Some(ref mut d) = fight.dragon {
            d.set_phase(DragonPhase::SittingFlaming, None);
            d.phase_ticks = 9;
        }
        fight
            .tick(&mut world, &mut entities, &mut events)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            entities
                .entities()
                .iter()
                .any(|e| !e.removed && e.type_id == EntityTypeId::AREA_EFFECT_CLOUD)
        );

        // Lethal head hit -> Dying phase -> 200 ticks -> 12,000 XP, exit portal, dragon_egg, 1st gateway.
        let _ = fight.damage_dragon_part(
            &mut entities,
            EnderDragonPartKind::Head,
            500.0,
            false,
            &mut events,
        );
        assert_eq!(
            fight.dragon.as_ref().map(|d| d.phase),
            Some(DragonPhase::Dying)
        );
        for _ in 0..DRAGON_DEATH_TICKS {
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert!(fight.dragon_killed);
        assert!(fight.previously_killed);
        assert_eq!(fight.gateways.len(), 1);
        let total_xp: u32 = events.xp_orbs.iter().map(|x| x.1).sum();
        assert_eq!(total_xp, DRAGON_FIRST_KILL_XP);

        let egg_id = block_from_name("dragon_egg").ok_or("dragon_egg")?;
        let ep_id = block_from_name("end_portal").ok_or("end_portal")?;
        assert_eq!(
            state_to_block(
                world
                    .get_block(BlockPos {
                        x: 0,
                        y: DEFAULT_END_PODIUM_Y + 4,
                        z: 0,
                    })
                    .map_err(|e| format!("{e:?}"))?
            ),
            Some(egg_id)
        );
        assert_eq!(
            state_to_block(
                world
                    .get_block(BlockPos {
                        x: 1,
                        y: DEFAULT_END_PODIUM_Y,
                        z: 1,
                    })
                    .map_err(|e| format!("{e:?}"))?
            ),
            Some(ep_id)
        );

        // Place 4 cardinal EndCrystals on podium rim and run respawn ritual -> fresh dragon + 500 XP 2nd kill.
        for pos in [
            [3.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, 0.5],
            [-2.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, 0.5],
            [0.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, 3.5],
            [0.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, -2.5],
        ] {
            let _ = entities
                .spawn_entity(EntityTypeId::END_CRYSTAL, DimensionId::End, pos)
                .map_err(|e| format!("{e:?}"))?;
        }
        let started = fight
            .try_respawn_dragon(&mut world, &entities)
            .map_err(|e| format!("{e:?}"))?;
        assert!(started);
        assert_eq!(
            fight.respawn.as_ref().map(|r| r.stage),
            Some(DragonRespawnStage::Start)
        );
        // Vanilla respawn stages: Start (1t) + Preparing (101t) + SummoningPillars (401t) + SummoningDragon (101t) = 604t.
        for tick in 0..604 {
            if (102..502).contains(&tick) {
                let stage = fight.respawn.as_ref().ok_or("early ritual completion")?;
                assert_eq!(stage.stage, DragonRespawnStage::SummoningPillars);
                assert_eq!(stage.stage_ticks, tick - 102);
            }
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert!(fight.respawn.is_none());
        assert!(!fight.dragon_killed);
        assert_eq!(fight.crystals_alive, 10);
        assert!(fight.dragon.is_some());

        // Second kill gives 500 XP and second gateway.
        events.xp_orbs.clear();
        let _ = fight.damage_dragon_part(
            &mut entities,
            EnderDragonPartKind::Head,
            500.0,
            false,
            &mut events,
        );
        for _ in 0..DRAGON_DEATH_TICKS {
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        let second_xp: u32 = events.xp_orbs.iter().map(|x| x.1).sum();
        assert_eq!(second_xp, DRAGON_SUBSEQUENT_KILL_XP);
        assert_eq!(fight.gateways.len(), 2);
        Ok(())
    }

    #[test]
    fn respawn_ritual_aborts_cleanly_if_ritual_crystal_destroyed() -> Result<(), String> {
        let mut world = EndTestWorld::new();
        let mut entities = EntityShardManager::new();
        let mut events = EndTestEvents::default();
        let mut fight = EndDragonFight::new(424242);
        fight
            .initialize_arena(&mut world, &mut entities)
            .map_err(|e| format!("{e:?}"))?;

        // Kill initial dragon first.
        let _ = fight.damage_dragon_part(
            &mut entities,
            EnderDragonPartKind::Head,
            500.0,
            false,
            &mut events,
        );
        for _ in 0..DRAGON_DEATH_TICKS {
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert!(fight.dragon_killed);

        // Place 4 cardinal EndCrystals on podium rim and start respawn ritual.
        let mut ritual_crystal_ids = Vec::new();
        for pos in [
            [3.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, 0.5],
            [-2.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, 0.5],
            [0.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, 3.5],
            [0.5, f64::from(DEFAULT_END_PODIUM_Y) + 1.0, -2.5],
        ] {
            let cid = entities
                .spawn_entity(EntityTypeId::END_CRYSTAL, DimensionId::End, pos)
                .map_err(|e| format!("{e:?}"))?;
            ritual_crystal_ids.push(cid);
        }
        let started = fight
            .try_respawn_dragon(&mut world, &entities)
            .map_err(|e| format!("{e:?}"))?;
        assert!(started);

        // Advance partway through PreparingToSummonPillars (50 ticks), then destroy 1 ritual crystal.
        for _ in 0..50 {
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(
            fight.respawn.as_ref().map(|r| r.stage),
            Some(DragonRespawnStage::PreparingToSummonPillars)
        );
        let destroyed = fight
            .damage_crystal(&mut entities, ritual_crystal_ids[0], &mut events)
            .map_err(|e| format!("{e:?}"))?;
        assert!(destroyed);

        // Next tick detects missing ritual crystal, aborts respawn, clears beams, and reopens exit portal.
        fight
            .tick(&mut world, &mut entities, &mut events)
            .map_err(|e| format!("{e:?}"))?;
        assert!(fight.respawn.is_none());
        assert!(fight.dragon_killed);
        assert!(fight.dragon.is_none());

        for &cid in &ritual_crystal_ids[1..] {
            let c = entities
                .get(cid)
                .ok_or("surviving ritual crystal missing")?;
            if let EntityKindState::EndCrystal(ref cs) = c.kind {
                assert_eq!(cs.beam_target, None);
            }
        }
        let ep_id = block_from_name("end_portal").ok_or("end_portal")?;
        assert_eq!(
            state_to_block(
                world
                    .get_block(BlockPos {
                        x: 1,
                        y: DEFAULT_END_PODIUM_Y,
                        z: 1,
                    })
                    .map_err(|e| format!("{e:?}"))?
            ),
            Some(ep_id)
        );

        // Subsequent ticks do not resume or spawn a dragon.
        for _ in 0..300 {
            fight
                .tick(&mut world, &mut entities, &mut events)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert!(fight.respawn.is_none());
        assert!(fight.dragon.is_none());
        assert!(fight.dragon_killed);
        Ok(())
    }

    #[test]
    fn ender_dragon_contact_damage_and_block_destruction() -> Result<(), String> {
        let mut world = EndTestWorld::new();
        let stone = default_state(block_from_name("stone").ok_or("stone")?).ok_or("stone st")?;
        let obsidian =
            default_state(block_from_name("obsidian").ok_or("obsidian")?).ok_or("obs st")?;

        let mut entities = EntityShardManager::new();
        let mut events = EndTestEvents::default();
        let mut fight = EndDragonFight::new(777);
        fight
            .initialize_arena(&mut world, &mut entities)
            .map_err(|e| format!("{e:?}"))?;

        let d_id = fight
            .dragon
            .as_ref()
            .map(|d| d.entity_id)
            .ok_or("missing dragon")?;
        if let Some(d_ent) = entities.get_mut(d_id) {
            d_ent.pos = [0.0, 80.0, 0.0];
            d_ent.yaw = 0.0;
        }
        if let Some(ref mut d_state) = fight.dragon {
            d_state.update_parts([0.0, 80.0, 0.0], 0.0);
        }

        // Place destructible stone & immune obsidian right inside dragon body AABB.
        let body_aabb = fight
            .dragon
            .as_ref()
            .ok_or("dragon")?
            .part(EnderDragonPartKind::Body)
            .aabb();
        let bx = body_aabb.min[0].floor() as i32 + 1;
        let by = body_aabb.min[1].floor() as i32 + 1;
        let bz = body_aabb.min[2].floor() as i32 + 1;
        let stone_pos = BlockPos {
            x: bx,
            y: by,
            z: bz,
        };
        let obs_pos = BlockPos {
            x: bx,
            y: by + 1,
            z: bz,
        };
        world
            .set_block(stone_pos, stone)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(obs_pos, obsidian)
            .map_err(|e| format!("{e:?}"))?;

        // Place a player intersecting the dragon's wing knockback box.
        let wing1_pos = fight
            .dragon
            .as_ref()
            .ok_or("dragon")?
            .part(EnderDragonPartKind::Wing1)
            .pos;
        let pid = entities.spawn_player(
            [5_u8; 16],
            DimensionId::End,
            [wing1_pos[0], wing1_pos[1] - 1.0, wing1_pos[2]],
        );

        fight
            .tick(&mut world, &mut entities, &mut events)
            .map_err(|e| format!("{e:?}"))?;

        assert_eq!(
            world.get_block(stone_pos).map_err(|e| format!("{e:?}"))?,
            VanillaBlockState::AIR,
            "dragon should destroy non-#dragon_immune stone"
        );
        assert_eq!(
            world.get_block(obs_pos).map_err(|e| format!("{e:?}"))?,
            obsidian,
            "dragon must preserve #dragon_immune obsidian"
        );
        let p = entities.get(pid).ok_or("player missing")?;
        assert!(p.health < 20.0, "dragon wing contact should damage player");
        assert!(
            p.vel[1] > 0.0,
            "dragon wing contact should knock player back"
        );
        Ok(())
    }

    #[test]
    fn arena_graph_routes_and_pitch_history() {
        let graph = DragonGraph::new(&EndTestWorld::new());
        for (i, mask) in [
            6146u32, 8197, 8202, 16404, 32808, 32848, 65696, 131392, 131712, 263424, 526848,
            525313, 1581057, 3166214, 2138120, 6373424, 4358208, 12910976, 9044480, 9706496,
            15216640, 13688832, 11763712, 8257536,
        ]
        .into_iter()
        .enumerate()
        {
            for j in 0..24 {
                assert_eq!(
                    DragonGraph::connected(i, j),
                    mask & (1 << j) != 0,
                    "{i}->{j}"
                );
                let path = graph.route(i, j, true);
                assert_eq!(path.first(), Some(&i));
                assert_eq!(path.last(), Some(&j));
                assert!(path.windows(2).all(|w| DragonGraph::connected(w[0], w[1])));
            }
        }
        assert!(graph.route(12, 16, false).iter().all(|&i| i >= 12));
        let mut state = EnderDragonState::new(1, [0.0, 64.0, 0.0], 1);
        for i in 1..=80 {
            state.update_parts([0.0, 64.0 + f64::from(i) * 0.25, 0.0], i as f32);
        }
        assert_eq!(state.history.sample(10), (81.5, 70.0));
        assert!(state.parts[0].pos[1] > 84.0 && state.parts[5].pos[1] < 84.0);
    }
}
