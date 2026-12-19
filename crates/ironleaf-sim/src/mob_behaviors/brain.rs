//! Per-entity sensors, expiring memories and mutually exclusive action flags.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Hold,
    Float,
    Flee,
    Attack,
    Breed,
    Visit,
    Wander,
    Look,
}

#[derive(Clone, Copy, Debug)]
pub struct GoalSpec {
    pub goal: Goal,
    pub flags: u8,
    pub priority: u8,
    pub interruptible: bool,
}

impl Goal {
    pub fn spec(self) -> GoalSpec {
        use Goal::*;
        let (priority, flags) = match self {
            Hold => (0, MOVE | LOOK | JUMP | TARGET),
            Float => (1, JUMP),
            Flee => (1, MOVE | LOOK),
            Attack => (2, MOVE | LOOK | TARGET),
            Breed => (3, MOVE | LOOK),
            Visit => (4, MOVE),
            Wander => (7, MOVE),
            Look => (8, LOOK),
        };
        GoalSpec {
            goal: self,
            priority,
            flags,
            interruptible: self != Hold,
        }
    }
}

pub const MOVE: u8 = 1;
pub const LOOK: u8 = 2;
pub const JUMP: u8 = 4;
pub const TARGET: u8 = 8;

#[derive(Debug, Clone, Default)]
pub struct GoalSelector {
    running: Vec<GoalSpec>,
}

impl GoalSelector {
    pub fn tick(&mut self, eligible: &[GoalSpec], disabled: u8) {
        self.running
            .retain(|old| old.flags & disabled == 0 && eligible.iter().any(|g| g.goal == old.goal));
        for &g in eligible {
            if g.flags & disabled != 0 || self.active(g.goal) {
                continue;
            }
            if self.running.iter().any(|old| {
                old.flags & g.flags != 0 && (!old.interruptible || old.priority <= g.priority)
            }) {
                continue;
            }
            self.running.retain(|old| old.flags & g.flags == 0);
            self.running.push(g);
        }
    }
    pub fn active(&self, goal: Goal) -> bool {
        self.running.iter().any(|g| g.goal == goal)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Work,
    Meet,
    Rest,
    Play,
    Panic,
    Fight,
}
#[derive(Clone, Copy, Debug)]
pub enum MemoryModuleType {
    NearestPlayer,
    NearestHostile,
    AttackTarget,
    BreedTarget,
}
#[derive(Clone, Copy, Debug)]
pub enum Sensor {
    Players,
    Hostiles,
}
#[derive(Clone, Debug, Default)]
pub struct Brain {
    pub goals: GoalSelector,
    pub activity: Activity,
    memories: [Option<(i32, u64)>; 4],
    next_scan: [u64; 2],
}

impl Brain {
    pub fn sense(&mut self, sensor: Sensor, tick: u64, find: impl FnOnce() -> Option<i32>) {
        if tick < self.next_scan[sensor as usize] {
            return;
        }
        let (kind, interval) = match sensor {
            Sensor::Players => (MemoryModuleType::NearestPlayer, 20),
            Sensor::Hostiles => (MemoryModuleType::NearestHostile, 10),
        };
        self.next_scan[sensor as usize] = tick.saturating_add(interval);
        self.remember(kind, find(), tick, interval);
    }
    pub fn remember(&mut self, kind: MemoryModuleType, id: Option<i32>, tick: u64, ttl: u64) {
        self.memories[kind as usize] = id.map(|id| (id, tick.saturating_add(ttl)));
    }
    pub fn recall(&self, kind: MemoryModuleType, tick: u64) -> Option<i32> {
        self.memories[kind as usize]
            .filter(|(_, until)| *until > tick)
            .map(|(id, _)| id)
    }

    pub fn schedule(day_time: u64, baby: bool) -> Activity {
        match day_time % 24000 {
            2000..=8999 if !baby => Activity::Work,
            9000..=10999 if !baby => Activity::Meet,
            3000..=5999 | 10000..=11999 if baby => Activity::Play,
            10..=11999 => Activity::Idle,
            _ => Activity::Rest,
        }
    }
}

use super::{EntityCategory, EntityTypeId as T, TargetSnap, dist_sq_3d, entities::MobBrainState};

/// Evaluate a species' target predicate before ranking eligible entities.
/// Retain a wolf's commanded target while it remains in range.
pub(super) fn select_target(
    ty: T,
    id: i32,
    pos: [f64; 3],
    brain: &MobBrainState,
    nearby: &[TargetSnap],
    range_sq: f64,
    bright: bool,
) -> Option<TargetSnap> {
    // These passive species can never match the attack predicate below.
    // Their look, panic, breeding and movement goals are handled separately.
    if matches!(ty, T::COW | T::PIG | T::SHEEP | T::CHICKEN | T::MOOSHROOM) {
        return None;
    }
    let range = if ty == T::GHAST { 4096.0 } else { range_sq };
    let monster = ty
        .meta()
        .is_some_and(|m| m.category == EntityCategory::Monster);
    let attacks_villagers = matches!(
        ty,
        T::ZOMBIE
            | T::HUSK
            | T::DROWNED
            | T::ZOMBIE_VILLAGER
            | T::VINDICATOR
            | T::PILLAGER
            | T::EVOKER
            | T::RAVAGER
    );
    let allowed = |s: &TargetSnap| {
        let t = s.type_id;
        match ty {
            T::SNOW_GOLEM | T::IRON_GOLEM => {
                (s.category == EntityCategory::Monster && (ty == T::SNOW_GOLEM || t != T::CREEPER))
                    || matches!(t, T::SLIME | T::MAGMA_CUBE)
                    || (ty == T::IRON_GOLEM
                        && !brain.player_created
                        && t == T::PLAYER
                        && brain.anger_target_uuid == Some(s.uuid))
            }
            T::WOLF => {
                Some(s.id) == brain.target_entity_id
                    || (brain.tamed_owner.is_none()
                        && brain.anger_ticks == 0
                        && matches!(t, T::SKELETON | T::SHEEP))
            }
            T::AXOLOTL => matches!(
                t,
                T::DROWNED
                    | T::GUARDIAN
                    | T::ELDER_GUARDIAN
                    | T::COD
                    | T::SALMON
                    | T::TROPICAL_FISH
            ),
            T::PIGLIN | T::PIGLIN_BRUTE => {
                (ty == T::PIGLIN_BRUTE || brain.piglin_barter_ticks == 0)
                    && ((t == T::PLAYER && (ty == T::PIGLIN_BRUTE || !s.wearing_gold))
                        || matches!(t, T::WITHER_SKELETON | T::WITHER))
            }
            T::ZOMBIFIED_PIGLIN => brain.anger_ticks > 0 && brain.anger_target_uuid == Some(s.uuid),
            T::SPIDER | T::CAVE_SPIDER => (!bright || brain.anger_ticks > 0) && t == T::PLAYER,
            T::ZOGLIN => s.health > 0.0 && !matches!(t, T::ZOGLIN | T::CREEPER),
            T::VEX => matches!(t, T::PLAYER | T::VILLAGER | T::IRON_GOLEM),
            T::ENDERMAN => Some(s.id) == brain.target_entity_id && brain.anger_ticks > 0,
            _ => {
                monster
                    && (t == T::PLAYER
                        || (attacks_villagers && t == T::VILLAGER)
                        || (ty == T::DROWNED && t == T::TURTLE))
            }
        }
    };
    nearby
        .iter()
        .filter(|s| s.id != id && s.alive && allowed(s) && dist_sq_3d(s.pos, pos) <= range)
        .min_by(|a, b| {
            let rank = |s: &TargetSnap| {
                if ty == T::WOLF && Some(s.id) == brain.target_entity_id {
                    -1.0
                } else {
                    dist_sq_3d(s.pos, pos)
                }
            };
            rank(a).total_cmp(&rank(b))
        })
        .copied()
}
