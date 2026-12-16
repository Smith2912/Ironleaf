//! Deterministic bounded Overworld mob AI, physics, and daylight burn rules
//! (`Pig`, `Cow`, `Sheep`, `Zombie`) aligned with Minecraft 26.3 (`70d65961`).

use ironleaf_model::BlockPos;

pub const DEFAULT_PASSIVE_DESPAWN_TICKS: u16 = 0;
pub const ZOMBIE_AGGRO_RADIUS: f64 = 16.0;
pub const ZOMBIE_MELEE_REACH: f64 = 2.0;
pub const ZOMBIE_ATTACK_DAMAGE: f32 = 3.0;
pub const ZOMBIE_ATTACK_COOLDOWN_TICKS: u8 = 20;
pub const ZOMBIE_DAYLIGHT_BURN_CUTOFF: i64 = 12_500;
pub const MOB_DAYLIGHT_FIRE_TICKS: u16 = 160;
pub const MOB_FIRE_DAMAGE_INTERVAL_TICKS: u16 = 20;
pub const MOB_FIRE_DAMAGE: f32 = 1.0;
pub const MOB_IFRAME_TICKS: u64 = 10;
pub const MOB_PANIC_TICKS: u16 = 60;
pub const MOB_GRAVITY: f64 = 0.08;
pub const MOB_TERMINAL_FALL_VELOCITY: f64 = -3.92;
pub const MOB_KNOCKBACK_HORIZONTAL: f64 = 0.4;
pub const MOB_KNOCKBACK_VERTICAL: f64 = 0.36;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MobKind {
    Pig,
    Cow,
    Sheep,
    Zombie,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobDropKind {
    Porkchop,
    Beef,
    Mutton,
    RottenFlesh,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobStats {
    pub max_health: f32,
    pub move_speed: f64,
    pub attack_damage: f32,
    pub attack_cooldown_ticks: u8,
    pub follow_range: f64,
    pub height_blocks: i32,
    pub daylight_sensitive: bool,
    pub hostile: bool,
}

impl MobKind {
    /// MC 26.3 (`70d65961`) verified base attributes (`Pig`, `AbstractCow`,
    /// `Sheep`, `Zombie`) with `16`-block active chase radius.
    pub const fn stats(self) -> MobStats {
        match self {
            Self::Pig => MobStats {
                max_health: 10.0,
                move_speed: 0.25,
                attack_damage: 0.0,
                attack_cooldown_ticks: 0,
                follow_range: 0.0,
                height_blocks: 1,
                daylight_sensitive: false,
                hostile: false,
            },
            Self::Cow => MobStats {
                max_health: 10.0,
                move_speed: 0.20,
                attack_damage: 0.0,
                attack_cooldown_ticks: 0,
                follow_range: 0.0,
                height_blocks: 2,
                daylight_sensitive: false,
                hostile: false,
            },
            Self::Sheep => MobStats {
                max_health: 8.0,
                move_speed: 0.23,
                attack_damage: 0.0,
                attack_cooldown_ticks: 0,
                follow_range: 0.0,
                height_blocks: 2,
                daylight_sensitive: false,
                hostile: false,
            },
            Self::Zombie => MobStats {
                max_health: 20.0,
                move_speed: 0.23,
                attack_damage: ZOMBIE_ATTACK_DAMAGE,
                attack_cooldown_ticks: ZOMBIE_ATTACK_COOLDOWN_TICKS,
                follow_range: ZOMBIE_AGGRO_RADIUS,
                height_blocks: 2,
                daylight_sensitive: true,
                hostile: true,
            },
        }
    }

    pub const fn drop_kind(self) -> MobDropKind {
        match self {
            Self::Pig => MobDropKind::Porkchop,
            Self::Cow => MobDropKind::Beef,
            Self::Sheep => MobDropKind::Mutton,
            Self::Zombie => MobDropKind::RottenFlesh,
        }
    }

    /// Deterministic drop count (`Pig 1..=3`, `Cow 1..=3`, `Sheep 1..=2`,
    /// `Zombie 0..=2`).
    pub const fn roll_drop_count(self, seed: u64) -> u32 {
        let mixed = splitmix64(seed);
        match self {
            Self::Pig | Self::Cow => 1 + (mixed % 3) as u32,
            Self::Sheep => 1 + (mixed % 2) as u32,
            Self::Zombie => (mixed % 3) as u32,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MobEntity {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub kind: MobKind,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub grounded: bool,
    pub health: f32,
    pub invulnerable_until_tick: u64,
    pub attack_cooldown: u8,
    pub wander_timer: u16,
    pub wander_dir: [f64; 2],
    pub panic_ticks: u16,
    pub on_fire_ticks: u16,
    pub despawn_ticks: u16,
}

impl MobEntity {
    pub fn new(entity_id: i32, uuid: [u8; 16], kind: MobKind, position: [f64; 3]) -> Self {
        Self {
            entity_id,
            uuid,
            kind,
            position,
            velocity: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            head_yaw: 0.0,
            grounded: true,
            health: kind.stats().max_health,
            invulnerable_until_tick: 0,
            attack_cooldown: 0,
            wander_timer: 0,
            wander_dir: [0.0, 0.0],
            panic_ticks: 0,
            on_fire_ticks: 0,
            despawn_ticks: DEFAULT_PASSIVE_DESPAWN_TICKS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerTarget {
    pub uuid: [u8; 16],
    pub position: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct MobStepOutcome {
    pub moved: bool,
    pub attacked_player: Option<([u8; 16], f32)>,
    pub damaged_by_fire: Option<f32>,
    pub died: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobHitOutcome {
    pub damage: f32,
    pub remaining_health: f32,
    pub knockback: [f64; 3],
    pub died: bool,
}

pub const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn horizontal_knockback(from_pos: [f64; 3], to_pos: [f64; 3]) -> [f64; 3] {
    let dx = to_pos[0] - from_pos[0];
    let dz = to_pos[2] - from_pos[2];
    let dist_sq = dx * dx + dz * dz;
    let (nx, nz) = if dist_sq > 1.0e-8 {
        let inv = 1.0 / dist_sq.sqrt();
        (dx * inv, dz * inv)
    } else {
        (1.0, 0.0)
    };
    [
        nx * MOB_KNOCKBACK_HORIZONTAL,
        MOB_KNOCKBACK_VERTICAL,
        nz * MOB_KNOCKBACK_HORIZONTAL,
    ]
}

fn yaw_from_delta(dx: f64, dz: f64) -> f32 {
    if dx * dx + dz * dz <= 1.0e-10 {
        0.0
    } else {
        (-dx).atan2(dz).to_degrees() as f32
    }
}

/// Apply player/external melee damage with 10-tick i-frames, knockback, and
/// passive panic-flee reaction. Returns `None` if already dead or invulnerable.
pub fn apply_mob_hit(
    mob: &mut MobEntity,
    attacker_pos: [f64; 3],
    damage: f32,
    world_tick: u64,
) -> Option<MobHitOutcome> {
    if mob.health <= 0.0 || world_tick < mob.invulnerable_until_tick || !damage.is_finite() {
        return None;
    }
    let applied = damage.max(0.0);
    let knockback = horizontal_knockback(attacker_pos, mob.position);
    mob.health = (mob.health - applied).max(0.0);
    mob.invulnerable_until_tick = world_tick.saturating_add(MOB_IFRAME_TICKS);
    mob.velocity = knockback;
    if !mob.kind.stats().hostile && mob.health > 0.0 {
        mob.panic_ticks = MOB_PANIC_TICKS;
        let dx = mob.position[0] - attacker_pos[0];
        let dz = mob.position[2] - attacker_pos[2];
        let len_sq = dx * dx + dz * dz;
        if len_sq > 1.0e-8 {
            let inv = 1.0 / len_sq.sqrt();
            mob.wander_dir = [dx * inv, dz * inv];
        } else {
            mob.wander_dir = [1.0, 0.0];
        }
        mob.wander_timer = MOB_PANIC_TICKS;
    }
    Some(MobHitOutcome {
        damage: applied,
        remaining_health: mob.health,
        knockback,
        died: mob.health <= 0.0,
    })
}

fn choose_wander_direction(mob: &mut MobEntity, world_tick: u64) {
    let seed = splitmix64(
        world_tick ^ (mob.entity_id as u64).wrapping_mul(0x517C_C1B7_2722_0A95) ^ 0xA5A5_5A5A,
    );
    // 25% pause intervals so passive mobs don't sprint perpetually.
    if seed.is_multiple_of(4) {
        mob.wander_dir = [0.0, 0.0];
        mob.wander_timer = 20 + ((seed >> 4) % 30) as u16;
    } else {
        let angle_idx = ((seed >> 8) % 16) as f64;
        let angle = angle_idx * (core::f64::consts::TAU / 16.0);
        mob.wander_dir = [angle.cos(), angle.sin()];
        mob.wander_timer = 30 + ((seed >> 16) % 50) as u16;
    }
}

fn column_clear(
    pos_x: f64,
    base_y: i32,
    pos_z: f64,
    height_blocks: i32,
    solid_at: &impl Fn(BlockPos) -> bool,
) -> bool {
    let bx = pos_x.floor() as i32;
    let bz = pos_z.floor() as i32;
    for dy in 0..height_blocks.max(1) {
        if solid_at(BlockPos {
            x: bx,
            y: base_y + dy,
            z: bz,
        }) {
            return false;
        }
    }
    true
}

/// Step one mob by 1 world tick: daylight burn, target chase / wander AI,
/// melee cooldown/attack, horizontal obstacle & 1-block step-up, and gravity.
pub fn tick_mob(
    mob: &mut MobEntity,
    world_tick: u64,
    day_time: i64,
    nearest_player: Option<PlayerTarget>,
    solid_at: impl Fn(BlockPos) -> bool,
    water_at: impl Fn(BlockPos) -> bool,
    sky_exposed: impl Fn(BlockPos) -> bool,
) -> MobStepOutcome {
    if mob.health <= 0.0 {
        return MobStepOutcome {
            moved: false,
            attacked_player: None,
            damaged_by_fire: None,
            died: false,
        };
    }

    let stats = mob.kind.stats();
    let prev_pos = mob.position;
    let prev_yaw = mob.yaw;
    mob.attack_cooldown = mob.attack_cooldown.saturating_sub(1);
    mob.panic_ticks = mob.panic_ticks.saturating_sub(1);

    let feet_block = BlockPos {
        x: mob.position[0].floor() as i32,
        y: mob.position[1].floor() as i32,
        z: mob.position[2].floor() as i32,
    };
    let head_block = BlockPos {
        x: feet_block.x,
        y: (mob.position[1] + f64::from(stats.height_blocks - 1)).floor() as i32,
        z: feet_block.z,
    };
    let in_water = water_at(feet_block) || water_at(head_block);
    let exposed_to_sky = sky_exposed(head_block);
    let daytime_sun = day_time.rem_euclid(24_000) < ZOMBIE_DAYLIGHT_BURN_CUTOFF;

    if in_water {
        mob.on_fire_ticks = 0;
    } else if stats.daylight_sensitive && daytime_sun && exposed_to_sky && mob.on_fire_ticks == 0 {
        mob.on_fire_ticks = MOB_DAYLIGHT_FIRE_TICKS;
    }

    let mut damaged_by_fire = None;
    if mob.on_fire_ticks > 0 {
        mob.on_fire_ticks -= 1;
        if mob
            .on_fire_ticks
            .is_multiple_of(MOB_FIRE_DAMAGE_INTERVAL_TICKS)
        {
            mob.health = (mob.health - MOB_FIRE_DAMAGE).max(0.0);
            damaged_by_fire = Some(MOB_FIRE_DAMAGE);
            if mob.health <= 0.0 {
                return MobStepOutcome {
                    moved: false,
                    attacked_player: None,
                    damaged_by_fire,
                    died: true,
                };
            }
        }
        if mob.on_fire_ticks == 0 && stats.daylight_sensitive && daytime_sun && exposed_to_sky {
            mob.on_fire_ticks = MOB_DAYLIGHT_FIRE_TICKS;
        }
    }

    let mut attacked_player = None;
    let mut ai_step = [0.0_f64; 2];

    if stats.hostile {
        let chased = nearest_player.and_then(|target| {
            let dx = target.position[0] - mob.position[0];
            let dy = target.position[1] - mob.position[1];
            let dz = target.position[2] - mob.position[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            (dist_sq <= stats.follow_range * stats.follow_range)
                .then_some((target, dx, dz, dist_sq))
        });

        if let Some((target, dx, dz, dist_sq)) = chased {
            let yaw = yaw_from_delta(dx, dz);
            mob.yaw = yaw;
            mob.head_yaw = yaw;
            let horiz_sq = dx * dx + dz * dz;
            if horiz_sq > 0.64 {
                let inv = 1.0 / horiz_sq.sqrt();
                let step = stats.move_speed * 0.5;
                ai_step = [dx * inv * step, dz * inv * step];
            }
            if dist_sq <= ZOMBIE_MELEE_REACH * ZOMBIE_MELEE_REACH && mob.attack_cooldown == 0 {
                mob.attack_cooldown = stats.attack_cooldown_ticks;
                attacked_player = Some((target.uuid, stats.attack_damage));
            }
        } else {
            if mob.wander_timer == 0 {
                choose_wander_direction(mob, world_tick);
            } else {
                mob.wander_timer -= 1;
            }
            let step = stats.move_speed * 0.4;
            ai_step = [mob.wander_dir[0] * step, mob.wander_dir[1] * step];
            if ai_step[0] != 0.0 || ai_step[1] != 0.0 {
                let yaw = yaw_from_delta(ai_step[0], ai_step[1]);
                mob.yaw = yaw;
                mob.head_yaw = yaw;
            }
        }
    } else {
        if mob.wander_timer == 0 {
            choose_wander_direction(mob, world_tick);
        } else {
            mob.wander_timer -= 1;
        }
        let mult = if mob.panic_ticks > 0 { 0.85 } else { 0.42 };
        let step = stats.move_speed * mult;
        ai_step = [mob.wander_dir[0] * step, mob.wander_dir[1] * step];
        if ai_step[0] != 0.0 || ai_step[1] != 0.0 {
            let yaw = yaw_from_delta(ai_step[0], ai_step[1]);
            mob.yaw = yaw;
            mob.head_yaw = yaw;
        }
    }

    // Horizontal motion with knockback + 1-block step-up.
    let total_dx = ai_step[0] + mob.velocity[0];
    let total_dz = ai_step[1] + mob.velocity[2];
    if total_dx.abs() > 1.0e-5 || total_dz.abs() > 1.0e-5 {
        let next_x = mob.position[0] + total_dx;
        let next_z = mob.position[2] + total_dz;
        let base_y = mob.position[1].floor() as i32;
        if column_clear(next_x, base_y, next_z, stats.height_blocks, &solid_at) {
            mob.position[0] = next_x;
            mob.position[2] = next_z;
        } else if mob.grounded
            && column_clear(next_x, base_y + 1, next_z, stats.height_blocks, &solid_at)
        {
            mob.position[0] = next_x;
            mob.position[1] = f64::from(base_y + 1);
            mob.position[2] = next_z;
        } else if !stats.hostile || nearest_player.is_none() {
            mob.wander_dir = [-mob.wander_dir[0], -mob.wander_dir[1]];
        }
    }
    mob.velocity[0] *= 0.6;
    mob.velocity[2] *= 0.6;
    if mob.velocity[0].abs() < 1.0e-4 {
        mob.velocity[0] = 0.0;
    }
    if mob.velocity[2].abs() < 1.0e-4 {
        mob.velocity[2] = 0.0;
    }

    // Gravity and vertical landing.
    let support_y = (mob.position[1] - 0.05).floor() as i32;
    let bx = mob.position[0].floor() as i32;
    let bz = mob.position[2].floor() as i32;
    let has_support = solid_at(BlockPos {
        x: bx,
        y: support_y,
        z: bz,
    });
    if !has_support || mob.velocity[1] > 0.0 {
        mob.velocity[1] = (mob.velocity[1] - MOB_GRAVITY).max(MOB_TERMINAL_FALL_VELOCITY);
        let next_y = mob.position[1] + mob.velocity[1];
        let land_y = next_y.floor() as i32;
        if mob.velocity[1] <= 0.0
            && solid_at(BlockPos {
                x: bx,
                y: land_y,
                z: bz,
            })
        {
            mob.position[1] = f64::from(land_y + 1);
            mob.velocity[1] = 0.0;
            mob.grounded = true;
        } else {
            mob.position[1] = next_y;
            mob.grounded = false;
        }
    } else {
        mob.velocity[1] = 0.0;
        mob.grounded = true;
    }

    let moved = (mob.position[0] - prev_pos[0]).abs() > 1.0e-4
        || (mob.position[1] - prev_pos[1]).abs() > 1.0e-4
        || (mob.position[2] - prev_pos[2]).abs() > 1.0e-4
        || (mob.yaw - prev_yaw).abs() > 0.5;

    MobStepOutcome {
        moved,
        attacked_player,
        damaged_by_fire,
        died: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_ground(pos: BlockPos) -> bool {
        pos.y <= 63
    }

    fn no_water(_pos: BlockPos) -> bool {
        false
    }

    fn open_sky(_pos: BlockPos) -> bool {
        true
    }

    #[test]
    fn passive_mob_wanders_steps_up_one_block_and_panics_when_hit() {
        let mut pig = MobEntity::new(100_001, [1; 16], MobKind::Pig, [0.5, 64.0, 0.5]);
        assert_eq!(pig.health, 10.0);

        // Step-up onto a 1-block ledge when solid block is in front at y=64.
        let hit = apply_mob_hit(&mut pig, [1.5, 64.0, 0.5], 2.0, 1);
        assert!(matches!(
            hit,
            Some(MobHitOutcome {
                damage: 2.0,
                remaining_health: 8.0,
                died: false,
                ..
            })
        ));
        assert!(pig.panic_ticks > 0);
        // Velocity pushes toward -x (away from [1.5, 64.0, 0.5]).
        let out = tick_mob(
            &mut pig,
            2,
            1000,
            None,
            |p| p.y <= 63 || (p.y == 64 && p.x < 0),
            no_water,
            open_sky,
        );
        assert!(out.moved);
        assert!(pig.position[0] < 0.5);
    }

    #[test]
    fn zombie_chases_attacks_with_cooldown_and_burns_in_daylight() {
        let mut zombie = MobEntity::new(100_002, [2; 16], MobKind::Zombie, [0.5, 64.0, 0.5]);
        let player = Some(PlayerTarget {
            uuid: [9; 16],
            position: [5.5, 64.0, 0.5],
        });

        // Night time: zombie chases without burning.
        for tick in 0..50_u64 {
            let out = tick_mob(
                &mut zombie,
                tick,
                14_000,
                player,
                flat_ground,
                no_water,
                open_sky,
            );
            assert_eq!(out.damaged_by_fire, None);
            if out.attacked_player.is_some() {
                assert_eq!(out.attacked_player, Some(([9; 16], 3.0)));
                break;
            }
        }
        assert!(zombie.position[0] > 3.0);
        assert!(zombie.attack_cooldown > 0);

        // Daylight burns zombie every 20 ticks; water quenches fire immediately.
        let mut fire_hits = 0_u32;
        for tick in 1..=60_u64 {
            let out = tick_mob(
                &mut zombie,
                tick,
                1000,
                None,
                flat_ground,
                no_water,
                open_sky,
            );
            if let Some(dmg) = out.damaged_by_fire {
                assert_eq!(dmg, 1.0);
                fire_hits += 1;
            }
        }
        assert_eq!(fire_hits, 3);
        assert_eq!(zombie.health, 17.0);

        // Stepping into water clears fire immediately and stops daylight burn.
        let water_out = tick_mob(
            &mut zombie,
            61,
            1000,
            None,
            flat_ground,
            |p| p.y == 64,
            open_sky,
        );
        assert_eq!(zombie.on_fire_ticks, 0);
        assert_eq!(water_out.damaged_by_fire, None);
    }

    #[test]
    fn mob_gravity_lands_on_solid_floor() {
        let mut sheep = MobEntity::new(100_003, [3; 16], MobKind::Sheep, [0.5, 67.0, 0.5]);
        sheep.grounded = false;
        for tick in 0..30_u64 {
            let _ = tick_mob(
                &mut sheep,
                tick,
                1000,
                None,
                flat_ground,
                no_water,
                open_sky,
            );
            if sheep.grounded {
                break;
            }
        }
        assert!(sheep.grounded);
        assert_eq!(sheep.position[1], 64.0);
    }
}
